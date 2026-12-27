use crate::*;
use calc_value::{CalcValue, CellKey, CoreRef, GridArea, SheetId, WorksheetErrorCode};
use std::collections::BTreeMap;

/// What an attempt that met a pending producer returns instead of a value: its return (or, before
/// entry, its argument preparation) is discarded, and the engine evaluates the formula again after
/// the producer. A nested xlUDF answers its caller with status 64 on seeing it. It is never a
/// refusal: no owner prefix (`dc-snz.`) is on it.
pub const UNCALCED_RETURN: &str = "dc-6332.11: status 64; this attempt is discarded";

/// Opaque nonzero C API sheet identities. Generational DNA identities never become pointers.
#[derive(Clone, Default, Debug)]
pub struct SheetMap {
    sheets: BTreeMap<SheetId, usize>,
    /// `by_handle[h - 1]` is the sheet with handle `h`: decode is an index, not a scan.
    by_handle: Vec<SheetId>,
}
impl SheetMap {
    pub fn encode(&mut self, sheet: SheetId) -> usize {
        let next = self.sheets.len() + 1;
        let handle = *self.sheets.entry(sheet).or_insert(next);
        if handle == next {
            self.by_handle.push(sheet);
        }
        handle
    }
    pub fn decode(&self, handle: usize) -> Option<SheetId> {
        handle
            .checked_sub(1)
            .and_then(|index| self.by_handle.get(index).copied())
    }
}

#[cfg(test)]
mod sheet_map_tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn encode_and_decode_round_trip_and_reject_out_of_range_handles() {
        let mut ids = calc_value::IdAllocator::<SheetId>::new();
        let mut map = SheetMap::default();
        let sheets: Vec<SheetId> = (0..1000).map(|_| ids.issue().unwrap()).collect();
        for (index, sheet) in sheets.iter().enumerate() {
            assert_eq!(map.encode(*sheet), index + 1);
        }
        for (index, sheet) in sheets.iter().enumerate() {
            assert_eq!(map.encode(*sheet), index + 1, "re-encoding keeps the handle");
            assert_eq!(map.decode(index + 1), Some(*sheet));
        }
        assert_eq!(map.decode(0), None);
        assert_eq!(map.decode(1001), None);
    }
}

pub fn error_number(error: WorksheetErrorCode) -> Option<i32> {
    Some(match error {
        WorksheetErrorCode::Null => 0,
        WorksheetErrorCode::Div0 => 7,
        WorksheetErrorCode::Value => 15,
        WorksheetErrorCode::Ref => 23,
        WorksheetErrorCode::Name => 29,
        WorksheetErrorCode::Num => 36,
        WorksheetErrorCode::NA => 42,
        WorksheetErrorCode::GettingData => 43,
        _ => return None,
    })
}

/// The area of an XLREF12: first row, last row, first column and last column, from 0.
pub fn rectangle([row_first, row_last, col_first, col_last]: [i32; 4], sheet: SheetId) -> Result<GridArea, String> {
    if row_first > row_last || col_first > col_last {
        return Err("inverted XLL rectangle".into());
    }
    let cell = |row: i32, col: i32| {
        let row = u32::try_from(row)
            .map_err(|_| "negative XLL row")?
            .checked_add(1)
            .ok_or("XLL row overflow")?;
        let col = u32::try_from(col)
            .map_err(|_| "negative XLL column")?
            .checked_add(1)
            .ok_or("XLL column overflow")?;
        CellKey::new(sheet, row, col).map_err(|e| e.to_string())
    };
    GridArea::new(
        cell(row_first, col_first)?,
        cell(row_last, col_last)?,
    )
    .map_err(|e| e.to_string())
}

/// The sheet an `xlSheetId` name designates. `[Book]Sheet` matches a whole stored name; a bare
/// `Sheet` matches the sheet part of the names in the selected sheet's workbook, or in the only
/// workbook there is. Comparison uses the engine's workbook-name case fold.
pub fn sheet_by_name(
    names: &BTreeMap<SheetId, String>,
    selected: Option<SheetId>,
    wanted: &str,
) -> Option<SheetId> {
    let wanted = calc_value::fold_workbook_name(wanted);
    if let Some((sheet, _)) = names.iter().find(|(_, n)| calc_value::fold_workbook_name(n) == wanted) {
        return Some(*sheet);
    }
    let split = |name: &str| -> (Option<String>, String) {
        match name.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
            Some((book, sheet)) => (Some(calc_value::fold_workbook_name(book)), calc_value::fold_workbook_name(sheet)),
            None => (None, calc_value::fold_workbook_name(name)),
        }
    };
    if wanted.starts_with('[') {
        return None;
    }
    let books: std::collections::BTreeSet<_> = names.values().map(|n| split(n).0).collect();
    let book = selected.and_then(|s| names.get(&s)).map(|n| split(n).0);
    let book = match book {
        Some(book) => book,
        None if books.len() == 1 => books.into_iter().next()?,
        None => return None,
    };
    names
        .iter()
        .find(|(_, n)| {
            let (b, sheet) = split(n);
            b == book && sheet == wanted
        })
        .map(|(s, _)| *s)
}

fn err(why: impl Into<String>) -> (i32, String) {
    (FAILED, why.into())
}

pub enum Coerced {
    /// Excel's status 32 with this error in the result operand.
    Failed(i32),
    NotModelled(String),
}

/// One value against a type mask; the bool says the answer is an xltypeInt.
pub fn coerce_mask(value: CalcValue, mask: u32) -> Result<(CalcValue, bool), Coerced> {
    if value.as_array().is_some() && mask & XL_MULTI != 0 {
        return Ok((value, false));
    }
    let value = match value.as_array() {
        Some(array) => array.get(0, 0).cloned().unwrap_or_else(CalcValue::empty),
        None => value,
    };
    let kind = match value.core_ref() {
        CoreRef::Number(_) => XL_NUM,
        CoreRef::Text(_) => XL_STR,
        CoreRef::Logical(_) => XL_BOOL,
        CoreRef::Error(_) => XL_ERR,
        _ => 0,
    };
    if kind != 0 && mask & kind != 0 {
        return Ok((value, false));
    }
    if let CoreRef::Error(code) = value.core_ref() {
        // An error converts only into an array holding it (x14: #N/A and #VALUE! to Multi).
        if mask & XL_MULTI != 0 {
            return Ok((
                CalcValue::array(calc_value::CalcArray::from_scalar(value)),
                false,
            ));
        }
        return Err(Coerced::Failed(error_operand_code(code)));
    }
    for target in [XL_NUM, XL_STR, XL_BOOL, XL_INT, XL_MULTI, XL_ERR] {
        if mask & target == 0 {
            continue;
        }
        if target == XL_ERR {
            // Any non-error value coerces to #VALUE! with status 0.
            return Ok((CalcValue::error(WorksheetErrorCode::Value), false));
        }
        match coerce(value.clone(), target) {
            Ok(converted) => return Ok((converted, target == XL_INT)),
            Err((_, why))
                if why.starts_with("dc-snz.2: xlCoerce text parsing")
                    || why.starts_with("dc-snz.2: worksheet callback") =>
            {
                return Err(Coerced::NotModelled(why));
            }
            Err(_) => continue,
        }
    }
    // Every allowed conversion failed (or the mask holds Ref alone for a value).
    Err(Coerced::Failed(15))
}
/// The XLOPER12 error code of a worksheet error (#VALUE! for one without an Excel 12 code).
pub fn error_operand_code(code: WorksheetErrorCode) -> i32 {
    error_number(code).unwrap_or(15)
}
thread_local! {
    static READING: std::cell::Cell<Option<calc_func::locale::CalcEnvironment>> = const { std::cell::Cell::new(None) };
}
/// Puts the settings of [`reading_with`] back.
pub struct Reading(Option<calc_func::locale::CalcEnvironment>);
impl Drop for Reading {
    fn drop(&mut self) {
        READING.set(self.0);
    }
}
/// While the answer lives, this thread turns text into numbers and numbers into text as the calculation does: with its
/// language, its currency and its clock. Excel gives a function that takes a number 5 for the text "R 5" in South Africa, and
/// this year's 2 January for "1/2". `None` leaves what holds already.
pub fn reading_with(environment: Option<calc_func::locale::CalcEnvironment>) -> Reading {
    let before = READING.get();
    if environment.is_some() {
        READING.set(environment);
    }
    Reading(before)
}
/// The settings of the call in hand; US English without a clock where nobody gave any.
fn reading() -> calc_func::locale::CalcEnvironment {
    let given = READING.get();
    let mut environment = given.unwrap_or(calc_func::locale::CalcEnvironment {
        compatibility_version: 1,
        excel_version: calc_func::ExcelVersion::NEWEST,
        date_system: calc_func::locale::DateSystem::System1900,
        profile: None,
        now: None,
    });
    environment.profile = environment.profile.or_else(|| calc_func::locale::FormatProfile::for_culture("en-US"));
    environment
}

/// The settings to give a call that runs on another thread.
pub fn reading_here() -> Option<calc_func::locale::CalcEnvironment> {
    READING.get()
}

/// The whole number that a parameter of a whole-number type gets for `number`, or `None` where the formula shows `#NUM!`.
/// Excel 16.0.20729: 0.5 gives 1, -0.5 gives 0, -0.6 and -1.5 give -1 and -2; the unsigned type takes the number without its
/// sign, so -0.5 gives 1; and the lowest `int` takes half a unit more.
pub fn whole_argument(kind: XllType, number: f64) -> Option<f64> {
    let nearest = |number: f64| if number < -0.5 { (number - 0.5).trunc() } else { (number + 0.5).trunc() };
    let (number, low, high): (f64, f64, f64) = match kind {
        XllType::Short | XllType::ShortPointer => (nearest(number), i16::MIN.into(), i16::MAX.into()),
        XllType::UShort => (nearest(number.abs()), 0., u16::MAX.into()),
        XllType::Int | XllType::IntPointer if number <= -2147483648.5 && number > -2147483649. => return Some(i32::MIN.into()),
        XllType::Int | XllType::IntPointer => (nearest(number), i32::MIN.into(), i32::MAX.into()),
        _ => return Some(number),
    };
    (low..=high).contains(&number).then_some(number)
}

pub fn coerce(value: CalcValue, kind: u32) -> Result<CalcValue, (i32, String)> {
    let matches = match kind {
        XL_NUM => value.as_number().is_some(),
        XL_INT => false,
        XL_STR => matches!(value.core_ref(), CoreRef::Text(_)),
        XL_BOOL => value.as_logical().is_some(),
        XL_MULTI => value.as_array().is_some(),
        XL_REF => value.as_reference().is_some(),
        _ => false,
    };
    if matches {
        return Ok(value);
    }
    match (value.core_ref(), kind) {
        (CoreRef::Text(t), XL_NUM | XL_INT) => {
            let number = calc_func::read_number_text(t.utf16_code_units(), &reading())
                .map_err(|_| err("dc-snz.2: xlCoerce text parsing is not modelled"))?
                .ok_or_else(|| err("xlCoerce text is not a number"))?;
            coerce(CalcValue::number(number), kind)
        }
        (CoreRef::Number(n), XL_INT) if n >= i32::MIN as f64 && n <= i32::MAX as f64 => {
            Ok(CalcValue::number(n.trunc()))
        }
        (CoreRef::Logical(b), XL_NUM | XL_INT) => Ok(CalcValue::number(f64::from(u8::from(b)))),
        (CoreRef::Empty | CoreRef::Missing, XL_NUM | XL_INT) => Ok(CalcValue::number(0.)),
        (CoreRef::Number(n), XL_BOOL) => Ok(CalcValue::logical(n != 0.)),
        (CoreRef::Empty | CoreRef::Missing, XL_BOOL) => Ok(CalcValue::logical(false)),
        (CoreRef::Text(t), XL_BOOL) => {
            let text = t.to_string_lossy();
            if text.eq_ignore_ascii_case("TRUE") {
                Ok(CalcValue::logical(true))
            } else if text.eq_ignore_ascii_case("FALSE") {
                Ok(CalcValue::logical(false))
            } else {
                Err((FAILED, "xlCoerce text is not a logical".into()))
            }
        }
        (CoreRef::Number(_) | CoreRef::Logical(_) | CoreRef::Empty | CoreRef::Missing, XL_STR) => {
            // Use the worksheet's existing number-to-text rules, including its
            // refusal for an unmodelled rounding case, rather than Rust display.
            worksheet_value("CONCATENATE", &[value]).map_err(err)
        }
        (_, XL_MULTI) if value.as_reference().is_none() => {
            Ok(CalcValue::array(calc_value::CalcArray::from_scalar(value)))
        }
        _ => Err((FAILED, "dc-snz.2: xlCoerce conversion not modelled".into())),
    }
}

pub fn worksheet_value(name: &str, values: &[CalcValue]) -> Result<CalcValue, String> {
    struct Given<'a>(&'a [CalcValue]);
    impl calc_func::PreparedArguments for Given<'_> {
        fn count(&self) -> usize {
            self.0.len()
        }
        fn argument(&mut self, index: usize) -> CalcValue {
            self.0[index].clone()
        }
    }
    let target = calc_func::catalogue()
        .resolve_surface(calc_func::Notation::Call, name)
        .map_err(|e| format!("dc-snz.2: worksheet callback {name}: {e:?}"))?;
    let environment = reading();
    calc_func::invoke(
        target,
        &mut Given(values),
        &mut calc_func::EvalServices::new(&calc_value::NumericMode::Fast).with_environment(&environment),
        &mut calc_func::FunctionCallScratch::new(),
    )
    .map_err(|e| format!("dc-snz.2: worksheet callback {name}: {e:?}"))
}


pub fn numeric(value: &CalcValue) -> Result<f64, String> {
    match value.core_ref() {
        CoreRef::Number(n) => Ok(n),
        CoreRef::Logical(b) => Ok(f64::from(u8::from(b))),
        CoreRef::Empty | CoreRef::Missing => Ok(0.),
        _ => Err("XLL requires a numeric argument".into()),
    }
}

pub fn worksheet_name(number: i32) -> Option<&'static str> {
    // New C API numbers are not serialized Ftab IDs. The original xlOil 0.22.1
    // dynamic-array probe uses 614 (observed in the paired Excel trace).
    if number == 614 {
        return calc_catalogue::declaration(calc_catalogue::ported::arrays::FILTER)
            .map(calc_catalogue::DeclarationRef::spelling);
    }
    calc_catalogue::binary_function(u16::try_from(number).ok()?)
        .map(|(spelling, _)| spelling)
        .or_else(|| later_worksheet_name(number))
}

/// The worksheet functions of Excel 2010 and 2013. The C API gives them numbers in the SDK's
/// `xlcall.h` (`xlfAggregate` to `xlfEncodeurl`), which no file stores: workbooks name them.
pub const LATER_WORKSHEET_FUNCTIONS: &[(i32, &str)] = &[
    (485, "AGGREGATE"),
    (486, "BINOM.DIST"),
    (487, "BINOM.INV"),
    (488, "CONFIDENCE.NORM"),
    (489, "CONFIDENCE.T"),
    (490, "CHISQ.TEST"),
    (491, "F.TEST"),
    (492, "COVARIANCE.P"),
    (493, "COVARIANCE.S"),
    (494, "EXPON.DIST"),
    (495, "GAMMA.DIST"),
    (496, "GAMMA.INV"),
    (497, "MODE.MULT"),
    (498, "MODE.SNGL"),
    (499, "NORM.DIST"),
    (500, "NORM.INV"),
    (501, "PERCENTILE.EXC"),
    (502, "PERCENTILE.INC"),
    (503, "PERCENTRANK.EXC"),
    (504, "PERCENTRANK.INC"),
    (505, "POISSON.DIST"),
    (506, "QUARTILE.EXC"),
    (507, "QUARTILE.INC"),
    (508, "RANK.AVG"),
    (509, "RANK.EQ"),
    (510, "STDEV.S"),
    (511, "STDEV.P"),
    (512, "T.DIST"),
    (513, "T.DIST.2T"),
    (514, "T.DIST.RT"),
    (515, "T.INV"),
    (516, "T.INV.2T"),
    (517, "VAR.S"),
    (518, "VAR.P"),
    (519, "WEIBULL.DIST"),
    (520, "NETWORKDAYS.INTL"),
    (521, "WORKDAY.INTL"),
    (522, "ECMA.CEILING"),
    (523, "ISO.CEILING"),
    (525, "BETA.DIST"),
    (526, "BETA.INV"),
    (527, "CHISQ.DIST"),
    (528, "CHISQ.DIST.RT"),
    (529, "CHISQ.INV"),
    (530, "CHISQ.INV.RT"),
    (531, "F.DIST"),
    (532, "F.DIST.RT"),
    (533, "F.INV"),
    (534, "F.INV.RT"),
    (535, "HYPGEOM.DIST"),
    (536, "LOGNORM.DIST"),
    (537, "LOGNORM.INV"),
    (538, "NEGBINOM.DIST"),
    (539, "NORM.S.DIST"),
    (540, "NORM.S.INV"),
    (541, "T.TEST"),
    (542, "Z.TEST"),
    (543, "ERF.PRECISE"),
    (544, "ERFC.PRECISE"),
    (545, "GAMMALN.PRECISE"),
    (546, "CEILING.PRECISE"),
    (547, "FLOOR.PRECISE"),
    (548, "ACOT"),
    (549, "ACOTH"),
    (550, "COT"),
    (551, "COTH"),
    (552, "CSC"),
    (553, "CSCH"),
    (554, "SEC"),
    (555, "SECH"),
    (556, "IMTAN"),
    (557, "IMCOT"),
    (558, "IMCSC"),
    (559, "IMCSCH"),
    (560, "IMSEC"),
    (561, "IMSECH"),
    (562, "BITAND"),
    (563, "BITOR"),
    (564, "BITXOR"),
    (565, "BITLSHIFT"),
    (566, "BITRSHIFT"),
    (567, "PERMUTATIONA"),
    (568, "COMBINA"),
    (569, "XOR"),
    (570, "PDURATION"),
    (571, "BASE"),
    (572, "DECIMAL"),
    (573, "DAYS"),
    (574, "BINOM.DIST.RANGE"),
    (575, "GAMMA"),
    (576, "SKEW.P"),
    (577, "GAUSS"),
    (578, "PHI"),
    (579, "RRI"),
    (580, "UNICHAR"),
    (581, "UNICODE"),
    (582, "MUNIT"),
    (583, "ARABIC"),
    (584, "ISOWEEKNUM"),
    (585, "NUMBERVALUE"),
    (586, "SHEET"),
    (587, "SHEETS"),
    (588, "FORMULATEXT"),
    (589, "ISFORMULA"),
    (590, "IFNA"),
    (591, "CEILING.MATH"),
    (592, "FLOOR.MATH"),
    (593, "IMSINH"),
    (594, "IMCOSH"),
    (595, "FILTERXML"),
    (596, "WEBSERVICE"),
    (597, "ENCODEURL"),
];

fn later_worksheet_name(number: i32) -> Option<&'static str> {
    let at = LATER_WORKSHEET_FUNCTIONS.binary_search_by_key(&number, |(number, _)| *number).ok()?;
    Some(LATER_WORKSHEET_FUNCTIONS[at].1)
}

pub fn normalize_return(value: CalcValue) -> CalcValue {
    if value.as_number().is_some_and(|n| !n.is_finite()) {
        CalcValue::error(WorksheetErrorCode::Num)
    } else if value.is_missing() || value.is_empty() {
        CalcValue::number(0.)
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text for a function that takes a number, on a South African PC (Excel 16.0.20729, 2026-12-27).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn text_becomes_a_number_in_the_language_and_the_year_of_the_calculation() {
        let number = |text: &str| {
            let value = CalcValue::text(calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect()));
            coerce(value, XL_NUM).ok().and_then(|value| value.as_number())
        };
        assert_eq!((number("$5"), number("R 5"), number("1/2")), (Some(5.), None, None));
        let mut environment = reading();
        environment.profile = calc_func::locale::FormatProfile::for_culture("en-ZA");
        environment.now = Some(46383.5);
        let here = reading_with(Some(environment));
        assert_eq!((number("$5"), number("R 5"), number("1/2")), (None, Some(5.), Some(46024.)));
        drop(here);
        assert_eq!(number("$5"), Some(5.));
    }
}
