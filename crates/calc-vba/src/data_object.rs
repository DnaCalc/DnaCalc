//! `MSForms.DataObject`, with which macros put a text on the clipboard and take one from it.
//!
//! It is DNA Calc's own on every system and at every macro level: Windows has one only where Office is installed, and at
//! Guarded no object from outside is made. What it gives and refuses is as Excel's does (CalcVBA's own DataObject, compared
//! in portable-host-cpa1).
//!
//! The person's clipboard is behind it only where the program gives one ([`set_text_clipboard`]) and the macro runs
//! Unguarded. Elsewhere the macros share one that nothing else sees.

use calcvba_com::platform::portable::DATA_OBJECT_MONIKER;
use calcvba_host_api::object::{DynamicArgument, DynamicMemberCall, EarlyMemberCall, HostObjectServices};
use calcvba_host_api::{HostObject, InterfaceId, TypedContext, TypedFault};
use calcvba_runtime::{Variant, default_error_message, variant_to_vba_string};
use std::{cell::RefCell, rc::Rc};

/// The person's clipboard, as far as text goes.
pub trait TextClipboard {
    fn text(&self) -> Option<String>;
    fn set_text(&self, text: &str) -> Result<(), String>;
}

thread_local! {
    static PERSONS: RefCell<Option<Rc<dyn TextClipboard>>> = const { RefCell::new(None) };
    /// What a macro put on the clipboard last, in all its formats.
    static KEPT: RefCell<Formats> = const { RefCell::new(Formats(Vec::new())) };
}

/// Gives macros of this thread the person's clipboard.
pub fn set_text_clipboard(clipboard: Option<Rc<dyn TextClipboard>>) {
    PERSONS.with(|persons| *persons.borrow_mut() = clipboard);
}

/// A clipboard format: a number (1 is text) or a name, in any case.
#[derive(Clone, Debug, PartialEq)]
enum Format {
    Number(i32),
    Name(String),
}

const TEXT: Format = Format::Number(1);

/// The texts held, by format, in UTF-16 as VBA has them.
#[derive(Clone, Default)]
struct Formats(Vec<(Format, Vec<u16>)>);

impl Formats {
    fn get(&self, format: &Format) -> Option<&[u16]> {
        // Format 13, Unicode text, is the text too.
        let format = if *format == Format::Number(13) { &TEXT } else { format };
        self.0.iter().find(|(held, _)| held == format).map(|(_, text)| &text[..])
    }

    fn set(&mut self, format: Format, text: Vec<u16>) {
        self.0.retain(|(held, _)| *held != format);
        self.0.push((format, text));
    }
}

struct DataObject {
    held: RefCell<Formats>,
    /// Whether it may reach the person's clipboard.
    persons: bool,
}

/// `IDataAutoWrapper`, {EC72F590-F375-11CE-B9E8-00AA006B1A69}, as the type library names it.
const INTERFACE: InterfaceId = [0x90, 0xf5, 0x72, 0xec, 0x75, 0xf3, 0xce, 0x11, 0xb9, 0xe8, 0x00, 0xaa, 0x00, 0x6b, 0x1a, 0x69];

/// Its class as a macro writes it for GetObject, or as the compiler asks for `New MSForms.DataObject`: the class has no ProgID.
pub(crate) fn is_class(name: &str) -> bool {
    [DATA_OBJECT_MONIKER, "MSForms.DataObject"].iter().any(|known| known.eq_ignore_ascii_case(name))
}

pub(crate) fn create(persons: bool) -> HostObject {
    let own = Rc::new(DataObject { held: RefCell::default(), persons });
    let identity = Rc::as_ptr(&own).cast();
    // SAFETY: the retained payload and the services keep this identity live.
    unsafe { HostObject::new_with_services(INTERFACE, vec![], own.clone(), identity, own) }
}

fn fault(number: i32, description: &str) -> TypedFault {
    TypedFault { number, description: description.into(), source: None, help_file: None, help_context: None }
}

fn plain(number: i32) -> TypedFault {
    fault(number, &default_error_message(number))
}

/// The arguments in the order of `parameters`, whatever the call's own order was.
fn ordered<const N: usize>(names: &[DynamicArgument], args: &[Variant], parameters: [&str; N]) -> Result<[Option<Variant>; N], TypedFault> {
    let mut values = [const { None }; N];
    for (at, value) in args.iter().enumerate() {
        let at = match names.get(at).and_then(|argument| argument.name.as_deref()) {
            Some(name) => parameters.iter().position(|known| known.eq_ignore_ascii_case(name)).ok_or_else(|| plain(448))?,
            None => at,
        };
        let place = values.get_mut(at).ok_or_else(|| plain(450))?;
        *place = (!crate::run_values::is_missing(value)).then(|| value.clone());
    }
    Ok(values)
}

fn format(value: Option<Variant>) -> Result<Format, TypedFault> {
    let Some(value) = value else { return Ok(TEXT) };
    match value.as_bstr() {
        Some(name) => Ok(Format::Name(name.as_str().to_lowercase())),
        None => crate::dialog::long_argument(&value).map(Format::Number).ok_or_else(|| plain(13)),
    }
}

impl DataObject {
    fn persons(&self) -> Option<Rc<dyn TextClipboard>> {
        PERSONS.with(|persons| persons.borrow().clone()).filter(|_| self.persons)
    }

    fn put(&self) -> Result<(), TypedFault> {
        let held = self.held.borrow().clone();
        if let Some(clipboard) = self.persons() {
            let text = held.get(&TEXT).map(String::from_utf16_lossy).unwrap_or_default();
            // CLIPBRD_E_CANT_OPEN is what Office gives while another program holds it.
            clipboard.set_text(&text).map_err(|_| fault(0x8004_01D0_u32 as i32, "DataObject:PutInClipboard OpenClipboard Failed"))?;
        }
        KEPT.with(|kept| *kept.borrow_mut() = held);
        Ok(())
    }

    fn take(&self) {
        let kept = KEPT.with(|kept| kept.borrow().clone());
        let Some(clipboard) = self.persons() else {
            *self.held.borrow_mut() = kept;
            return;
        };
        let text = clipboard.text().map(|text| text.encode_utf16().collect::<Vec<_>>());
        // Another program has written since, or none has.
        *self.held.borrow_mut() = match text {
            Some(text) if kept.get(&TEXT) != Some(&text[..]) => Formats(vec![(TEXT, text)]),
            Some(_) => kept,
            None => Formats::default(),
        };
    }

    fn call(&self, member: &str, names: &[DynamicArgument], args: &[Variant]) -> Result<Variant, TypedFault> {
        Ok(match member.to_ascii_lowercase().as_str() {
            "settext" => {
                let [text, named] = ordered(names, args, ["StoreData", "Format"])?;
                let text = variant_to_vba_string(&text.ok_or_else(|| plain(449))?).map_err(|_| plain(13))?;
                self.held.borrow_mut().set(format(named)?, text.payload_units().to_vec());
                Variant::empty()
            }
            "gettext" => {
                let [named] = ordered(names, args, ["Format"])?;
                let held = self.held.borrow();
                let text = held.get(&format(named)?);
                Variant::from_utf16_units(
                    text.ok_or_else(|| fault(0x8004_0064_u32 as i32, "DataObject:GetText Invalid FORMATETC structure"))?,
                )
            }
            "getformat" => {
                let [named] = ordered(names, args, ["Format"])?;
                let named = format(Some(named.ok_or_else(|| plain(449))?))?;
                Variant::from_bool(self.held.borrow().get(&named).is_some())
            }
            "clear" => {
                self.held.borrow_mut().0.clear();
                Variant::empty()
            }
            "putinclipboard" => {
                self.put()?;
                Variant::empty()
            }
            "getfromclipboard" => {
                self.take();
                Variant::empty()
            }
            "startdrag" => return Err(fault(445, "DNA Calc does not model DataObject.StartDrag yet (dc-jiaqa)")),
            _ => return Err(plain(438)),
        })
    }
}

impl HostObjectServices for DataObject {
    fn answers_members(&self) -> bool {
        true
    }

    fn changes_arguments(&self) -> bool {
        false
    }

    fn has_member(&self, name: &str) -> bool {
        ["Clear", "GetFormat", "GetFromClipboard", "GetText", "PutInClipboard", "SetText", "StartDrag"]
            .iter()
            .any(|known| known.eq_ignore_ascii_case(name))
    }

    fn type_name(&self) -> Option<String> {
        Some("IDataAutoWrapper".into())
    }

    fn invoke_dynamic(&self, call: &DynamicMemberCall, args: &mut [Variant], _: &mut TypedContext) -> Result<Variant, TypedFault> {
        self.call(call.name.as_deref().unwrap_or_default(), &call.arguments, args)
    }

    fn invoke_early(&self, call: &EarlyMemberCall<'_>, args: &mut [Variant], _: &mut TypedContext) -> Result<Variant, TypedFault> {
        self.call(call.name, call.arguments, args)
    }
}
