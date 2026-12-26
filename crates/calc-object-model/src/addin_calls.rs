//! The object model for add-ins that have the Excel C API and no COM: an add-in rebuilt for Linux or for a
//! browser. One `Excel12` function of DNA Calc's own, `xlDnaObject`, carries one member call.
//!
//! Its operands are worksheet values, which cross every C API host as they are:
//!
//! 1. the target: 0 for the Application, or the number of an object an earlier call answered;
//! 2. the member's name, in any case; `""` with `release`;
//! 3. `get`, `put`, `call` or `release` ([`InvokeKind::Get`] also finds a method, as Automation does), or `listen`,
//!    `event` or `cancel` ([`crate::addin_events`]), `describe` or `constant` ([`described`], [`constant`]), or `message` with a text, a title and the number of `MsgBox`'s buttons,
//!    which shows a message box where the program has a window ([`AddinObjects::shows_messages`]), or `runs` of a workbook:
//!    whether VBA that the add-in writes into it runs and may call the add-in ([`ObjectModel::runs_written_code`]);
//! 4. the types of the arguments, separated by spaces, or `""` when each is what it looks like;
//! 5. the arguments, up to the last one given. A `put` ends with the assigned value. `release` takes numbers of
//!    objects that the add-in does not use any more.
//!
//! The type of an argument is a letter of [`letter`]'s table. `a1,1` is an array with its lower bounds, `r0` one
//! of one dimension; `a1,1:v2d` gives the letters of its elements, each with how often it repeats, when some are
//! not `v`. `k` is the `IRibbonControl` of a callback that the add-in passes on: its id and its tag, with a line break between.
//!
//! The answer is an array. Its first cell has the type, with an object's class after it as in `o:Range`. One
//! value is in the cell to the right, and an array has its rows below. A call that fails answers `x`, with the
//! Automation error number and the description below each other in the second column.

use crate::addin_events::let_go;
use crate::profile::worksheet_function::{from_calc, to_calc};
use crate::descriptor::TypeRef;
use crate::{AutoArray, AutoArrayShape, AutoError, AutoValue, Call, Descriptor, InvokeKind, ObjectKey, ObjectModel, ObjectRef, ParamFlag};
use calc_func::StoredReference;
use calc_value::{ArrayShape, CalcArray, CalcValue, ExcelText};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

const OWNER: &str = "dc-4oxcr";

/// The objects the add-ins of one program hold, by the number that stands for each.
#[derive(Default)]
pub struct AddinObjects {
    held: RefCell<BTreeMap<u64, Rc<ObjectRef>>>,
    last: Cell<u64>,
    pub(crate) listeners: crate::addin_events::Listeners,
    messages: RefCell<Option<ShowMessage>>,
}

/// Shows a message box and waits: its text, its title and `MsgBox`'s number for its buttons. The answer is `MsgBox`'s too, or
/// `None` when it has no such buttons.
pub type ShowMessage = Rc<dyn Fn(&str, &str, i32) -> Option<i32>>;

impl AddinObjects {
    /// Objects whose numbers come after `first`.
    pub fn numbered_from(first: u64) -> Self {
        Self { last: Cell::new(first), ..Self::default() }
    }

    /// Let add-ins show message boxes, through `show`.
    pub fn shows_messages(&self, show: ShowMessage) {
        self.messages.replace(Some(show));
    }

    /// Show a message box and wait. `None` in a program without a window, or when it has no such buttons.
    pub fn message(&self, text: &str, title: &str, buttons: i32) -> Option<i32> {
        let show = self.messages.borrow().clone();
        show.and_then(|show| show(text, title, buttons))
    }

    /// How many objects are held and not released.
    pub fn held(&self) -> usize {
        self.held.borrow().len()
    }

    /// Answer one `xlDnaObject` call on `model`.
    pub fn call(&self, model: &dyn ObjectModel, operands: &[CalcValue]) -> CalcValue {
        let answer = match operands {
            [_, _, how, ..] if how.as_text().is_some_and(|how| how.to_string_lossy() == "event") => self.next_event(),
            _ => self.invoke(model, operands).and_then(|value| self.answer(model, value)),
        };
        answer.unwrap_or_else(|error| {
            let table = vec![
                vec![word("x"), CalcValue::number(f64::from(error.number()))],
                vec![CalcValue::empty(), word(&error.description())],
            ];
            CalcValue::array(CalcArray::from_rows(table).expect("two rows of two"))
        })
    }

    /// Give up every object, as when the last add-in is unloaded or another workbook is served.
    pub fn release_all(&self, model: &dyn ObjectModel) {
        self.forget_workbook(model);
        for object in self.held.take().into_values() {
            let_go(model, object);
        }
    }

    fn object(&self, number: f64) -> Result<ObjectRef, AutoError> {
        self.held.borrow().get(&(number as u64)).map(|held| ObjectRef::clone(held)).ok_or(AutoError::Disconnected)
    }

    fn invoke(&self, model: &dyn ObjectModel, operands: &[CalcValue]) -> Result<AutoValue, AutoError> {
        let [target, member, how, types, given @ ..] = operands else {
            return Err(crate::geometry::bad_count());
        };
        let words = [member, how, types].map(|operand| match operand.as_text() {
            Some(text) => text.to_string_lossy(),
            None => String::new(),
        });
        let [name, how, types] = &words;
        if how == "release" {
            for number in given.iter().filter_map(CalcValue::as_number) {
                let object = self.held.borrow_mut().remove(&(number as u64));
                if let Some(object) = object {
                    let_go(model, object);
                }
            }
            return Ok(AutoValue::Empty);
        }
        if how == "message" {
            let [text, title, buttons] = given else { return Err(crate::geometry::bad_count()) };
            let word = |value: &CalcValue| value.as_text().map(|text| text.to_string_lossy()).unwrap_or_default();
            let buttons = buttons.as_number().ok_or_else(crate::geometry::type_mismatch)? as i32;
            let answer = self.message(&word(text), &word(title), buttons);
            return answer.map(AutoValue::I4).ok_or_else(|| AutoError::NotModelled { what: "a message box with these buttons".into(), owner: OWNER });
        }
        if how == "constant" {
            return constant(name).map(|value| AutoValue::I4(value as i32)).ok_or_else(|| AutoError::excel(438, format!("There is no constant {name}")));
        }
        let number = target.as_number().ok_or_else(crate::geometry::type_mismatch)?;
        let target = if number == 0. { model.application() } else { self.object(number)? };
        if how == "cancel" {
            self.listeners.cancel.set(given.first().and_then(CalcValue::as_logical).ok_or_else(crate::geometry::type_mismatch)?);
            return Ok(AutoValue::Empty);
        }
        if how == "listen" {
            let command = given.first().and_then(CalcValue::as_text).ok_or_else(crate::geometry::bad_count)?;
            return self.listen(target, number, name, &command.to_string_lossy());
        }
        if how == "describe" {
            return described(&target, name).map(|text| AutoValue::Text(ExcelText::from_interop_assignment(&text))).ok_or_else(|| no_member(&target, name));
        }
        if how == "runs" {
            return Ok(AutoValue::Bool(model.runs_written_code(&target)));
        }
        let mut types = types.split_ascii_whitespace();
        let args = given
            .iter()
            .map(|value| self.argument(types.next().unwrap_or("v"), value))
            .collect::<Result<Vec<_>, _>>()?;
        Self::member(model, &target, name, how, args)
    }

    /// Call member `name` of `target` by its name, with Automation values: `how` is `get`, `put` or `call`.
    pub fn member(model: &dyn ObjectModel, target: &ObjectRef, name: &str, how: &str, mut args: Vec<AutoValue>) -> Result<AutoValue, AutoError> {
        let kinds: &[InvokeKind] = match how {
            "get" => &[InvokeKind::Get, InvokeKind::Method],
            "put" => &[InvokeKind::Put, InvokeKind::Putref],
            "call" => &[InvokeKind::Method, InvokeKind::Get],
            _ => return Err(crate::geometry::type_mismatch()),
        };
        let descriptor = Descriptor::get();
        let interface = target.interface;
        let member = kinds.iter().find_map(|kind| descriptor.member(interface, name, *kind)).ok_or_else(|| no_member(target, name))?;
        let declared = member.arguments().count();
        // The assigned value is the last argument, after the optional ones that were left out.
        if how == "put" && !args.is_empty() && args.len() < declared {
            let assigned = args.pop().expect("it is not empty");
            args.resize(declared - 1, AutoValue::Missing);
            args.push(assigned);
        }
        // `Cells(1, 10)`: Cells takes no argument, so they are for the default member of what it answers.
        if declared == 0 && how != "put" && !args.is_empty() && member.invoke == InvokeKind::Get {
            let got = model.invoke(target, &Call { interface, member, args: Vec::new(), lcid: 0 })?;
            let AutoValue::Object(found) = &got else { return Err(crate::geometry::bad_count()) };
            let members = descriptor.members(found.interface);
            let default = members.into_iter().find(|member| member.dispid == 0 && member.invoke == InvokeKind::Get);
            let default = default.ok_or_else(crate::geometry::bad_count)?;
            let answer = model.invoke(found, &Call { interface: found.interface, member: default, args, lcid: 0 });
            model.released(found);
            return answer;
        }
        for (given, param) in args.iter_mut().zip(member.arguments()) {
            if let AutoValue::Bool(yes) = given
                && takes_number(&param.type_ref())
            {
                // Automation's own change of type: `True` for an MsoTriState is msoTrue.
                *given = AutoValue::I4(-i32::from(*yes));
            }
        }
        model.invoke(target, &Call { interface, member, args, lcid: 0 })
    }

    fn argument(&self, kind: &str, value: &CalcValue) -> Result<AutoValue, AutoError> {
        let mismatch = crate::geometry::type_mismatch;
        let (form, letters) = kind.split_once(':').unwrap_or((kind, ""));
        if form == "o" {
            return self.object(value.as_number().ok_or_else(mismatch)?).map(AutoValue::Object);
        }
        if form == "k" {
            let control = value.as_text().ok_or_else(mismatch)?.to_string_lossy();
            let (id, tag) = control.split_once('\n').ok_or_else(mismatch)?;
            let interface = Descriptor::get().id("IRibbonControl").expect("Office's IRibbonControl is described");
            return Ok(AutoValue::Object(ObjectRef::new(interface, ObjectKey::RibbonControl { id: id.into(), tag: tag.into() })));
        }
        let cells = |value: &CalcValue| {
            let mut letters = unpacked(letters).ok_or_else(mismatch)?.into_iter().chain(std::iter::repeat(b'v'));
            let mut cell = |cell| simple(letters.next().expect("it never ends"), cell);
            match value.as_array() {
                Some(array) => array.iter_row_major().map(cell).collect(),
                None => Ok(vec![cell(value)?]),
            }
        };
        let shape = value.as_array().map_or(ArrayShape { rows: 1, cols: 1 }, CalcArray::shape);
        if let Some(lower) = form.strip_prefix('r') {
            return Ok(AutoValue::Array(Box::new(AutoArray::vector(lower.parse().map_err(|_| mismatch())?, cells(value)?))));
        }
        if let Some(lower) = form.strip_prefix('a') {
            let lower = lower
                .split_once(',')
                .and_then(|(rows, columns)| Some((rows.parse().ok()?, columns.parse().ok()?)))
                .ok_or_else(mismatch)?;
            let array = AutoArray::matrix(shape.rows as u32, shape.cols as u32, lower, cells(value)?);
            return Ok(AutoValue::Array(Box::new(array)));
        }
        if let (b"v", Some(cells)) = (form.as_bytes(), value.as_reference()) {
            let interface = Descriptor::get().id("Range").expect("Range is described");
            return Ok(AutoValue::Object(ObjectRef::new(interface, ObjectKey::Range(StoredReference::Inline(cells.clone())))));
        }
        match form.as_bytes() {
            [letter] => simple(*letter, value),
            _ => Err(mismatch()),
        }
    }

    /// Keep an object for an add-in: the number that stands for it.
    pub(crate) fn hold(&self, object: Rc<ObjectRef>) -> u64 {
        let number = self.last.get() + 1;
        self.last.set(number);
        self.held.borrow_mut().insert(number, object);
        number
    }

    fn answer(&self, model: &dyn ObjectModel, value: AutoValue) -> Result<CalcValue, AutoError> {
        let table = match value {
            AutoValue::Object(object) => {
                let kind = word(&object_kind(&object));
                vec![vec![kind, CalcValue::number(self.hold(Rc::new(object)) as f64)]]
            }
            AutoValue::Array(array) => {
                let form = match array.shape {
                    AutoArrayShape::Vector { lower } => format!("r{lower}"),
                    AutoArrayShape::Matrix { lower: (rows, columns), .. } => format!("a{rows},{columns}"),
                };
                let (_, columns) = array.grid_size();
                if columns == 0 || array.values.is_empty() {
                    return Ok(pair(&format!("{form}:"), CalcValue::empty()));
                }
                let mut letters = Vec::with_capacity(array.values.len());
                let mut cells = Vec::with_capacity(array.values.len());
                for value in array.values {
                    if let AutoValue::Object(object) = &value {
                        model.released(object);
                    }
                    let (letter, cell) = letter(value)?;
                    letters.push(letter);
                    cells.push(cell);
                }
                let kind = if letters.iter().all(|letter| *letter == 'v') { form } else { format!("{form}:{}", packed(&letters)) };
                if kind.len() > 32_767 {
                    return Err(AutoError::not_modelled("so large an array of mixed types", OWNER));
                }
                let mut head = vec![CalcValue::empty(); columns as usize];
                head[0] = word(&kind);
                let mut rows = vec![head];
                rows.extend(cells.chunks(columns as usize).map(<[_]>::to_vec));
                rows
            }
            value => {
                let (letter, cell) = letter(value)?;
                return Ok(pair(&letter.to_string(), cell));
            }
        };
        Ok(CalcValue::array(CalcArray::from_rows(table).ok_or_else(crate::geometry::type_mismatch)?))
    }
}

pub(crate) fn word(text: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_utf16_code_units(text.encode_utf16().collect()))
}

/// `vvd` as `v2d`.
fn packed(letters: &[char]) -> String {
    letters
        .chunk_by(|one, next| one == next)
        .map(|run| if run.len() == 1 { run[0].to_string() } else { format!("{}{}", run[0], run.len()) })
        .collect()
}

fn unpacked(text: &str) -> Option<Vec<u8>> {
    let mut letters = Vec::new();
    let mut rest = text;
    while let Some(letter) = rest.bytes().next() {
        if !letter.is_ascii_alphabetic() {
            return None;
        }
        let digits = rest[1..].bytes().take_while(u8::is_ascii_digit).count();
        let count = if digits == 0 { 1 } else { rest[1..=digits].parse::<u32>().ok()? };
        // No array of a call has more elements than a worksheet's column.
        if letters.len() + count as usize > 1_048_576 {
            return None;
        }
        letters.resize(letters.len() + count as usize, letter);
        rest = &rest[1 + digits..];
    }
    Some(letters)
}

pub(crate) fn pair(kind: &str, value: CalcValue) -> CalcValue {
    CalcValue::array(CalcArray::from_rows(vec![vec![word(kind), value]]).expect("one row of two"))
}

pub(crate) fn object_kind(object: &ObjectRef) -> String {
    format!("o:{}", class(object))
}

/// The class name a client knows the object by: `Workbook` for the interface `_Workbook`.
fn class(object: &ObjectRef) -> String {
    Descriptor::get().ty(object.interface).name.trim_start_matches('_').to_owned()
}

fn takes_number(ty: &TypeRef) -> bool {
    match ty {
        TypeRef::Base(base) => matches!(base.as_str(), "I2" | "I4" | "INT" | "R4" | "R8"),
        TypeRef::Enum { .. } => true,
        TypeRef::Alias { base, .. } => takes_number(base),
        _ => false,
    }
}

fn no_member(object: &ObjectRef, name: &str) -> AutoError {
    AutoError::excel(438, format!("Object doesn't support this property or method: {}.{name}", class(object)))
}

/// What a member is, for a language that asks before it calls: `method` or `property`, then the names of its arguments, each
/// after a space, with a `?` behind those that can be left out. Of a property, they are those of reading it.
fn described(object: &ObjectRef, name: &str) -> Option<String> {
    let kinds = [(InvokeKind::Get, "property"), (InvokeKind::Method, "method"), (InvokeKind::Put, "property")];
    let found = |(kind, word)| Descriptor::get().member(object.interface, name, kind).map(|member| (member, word));
    let (member, word) = kinds.into_iter().find_map(found)?;
    let mut text = word.to_owned();
    if member.invoke == InvokeKind::Put {
        return Some(text);
    }
    for argument in member.arguments() {
        text.push(' ');
        text.push_str(argument.name.as_deref().unwrap_or("Arg"));
        if argument.has(ParamFlag::Optional) || argument.has(ParamFlag::Hasdefault) {
            text.push('?');
        }
    }
    Some(text)
}

/// The value of a constant such as `xlUp`, by its name in any case.
fn constant(name: &str) -> Option<i64> {
    let enumerations = |library| Descriptor::get().enumerations(library).iter();
    let mut members = enumerations("Excel").chain(enumerations("Office")).flat_map(|held| &held.members);
    members.find(|member| member.name.eq_ignore_ascii_case(name)).map(|member| member.value)
}

/// A value's letter, and what stands for it on a worksheet: `v` is a number, text, a logical, an error or
/// nothing, as it is; `e` the Automation number of another error; `n` nothing; `l` Null; `m` left out; `i` a whole
/// number; `d` a date's serial number; `c` Currency, as the text of its ten thousandths.
pub(crate) fn letter(value: AutoValue) -> Result<(char, CalcValue), AutoError> {
    Ok(match value {
        AutoValue::Empty => ('v', CalcValue::empty()),
        AutoValue::Null => ('l', CalcValue::empty()),
        AutoValue::Missing => ('m', CalcValue::empty()),
        AutoValue::I2(number) => ('i', CalcValue::number(f64::from(number))),
        AutoValue::I4(number) => ('i', CalcValue::number(f64::from(number))),
        AutoValue::Date(serial) => ('d', CalcValue::number(serial)),
        AutoValue::Currency(amount) => ('c', word(&amount.to_string())),
        AutoValue::Error(number) => match to_calc(&value) {
            Ok(error) => ('v', error),
            Err(_) => ('e', CalcValue::number(f64::from(number))),
        },
        AutoValue::R4(_) | AutoValue::R8(_) | AutoValue::Bool(_) | AutoValue::Text(_) => ('v', to_calc(&value)?),
        AutoValue::Object(_) | AutoValue::Foreign(_) | AutoValue::Array(_) => {
            return Err(AutoError::not_modelled("this value for an add-in without COM", OWNER));
        }
    })
}

fn simple(letter: u8, value: &CalcValue) -> Result<AutoValue, AutoError> {
    let mismatch = crate::geometry::type_mismatch;
    let number = || value.as_number().ok_or_else(mismatch);
    Ok(match letter {
        b'v' => from_calc(value)?,
        b'n' => AutoValue::Empty,
        b'l' => AutoValue::Null,
        b'm' => AutoValue::Missing,
        b'i' => AutoValue::I4(number()? as i32),
        b'd' => AutoValue::Date(number()?),
        b'c' => AutoValue::Currency(value.as_text().and_then(|text| text.to_string_lossy().parse().ok()).ok_or_else(mismatch)?),
        b'e' => AutoValue::Error(number()? as i32),
        _ => return Err(mismatch()),
    })
}
