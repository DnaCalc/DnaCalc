use crate::callbacks::Frame;
use crate::function::PageFunction;
use crate::wire::{In, Out};
use crate::{AddinLink, Serve};
use calc_fml::{CallableProvider, CallableTable};
use calc_xll_values::{RegistrationDocs, SheetMap, XllSignature};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// One loaded add-in. Its functions stay callable until [`PageXll::close`]; after that they are `#NAME?`.
pub struct PageXll {
    addin: Rc<Addin>,
}

/// What the add-in's functions and the answers to its calls share.
pub(crate) struct Addin {
    /// The file's name: what `xlGetName` answers and `xlfRegister` takes back.
    pub file: String,
    link: Rc<dyn AddinLink>,
    pub state: RefCell<State>,
}

#[derive(Default)]
pub(crate) struct State {
    pub registrations: BTreeMap<u64, Rc<Registration>>,
    /// Folded worksheet names; the latest registration of a name has it.
    pub names: BTreeMap<String, u64>,
    pub sheets: SheetMap,
    /// Why calls of the add-in were refused outside a formula.
    pub refusals: Vec<String>,
    pub closed: bool,
}

pub(crate) struct Registration {
    pub id: u64,
    pub name: String,
    pub procedure: String,
    pub type_text: String,
    pub signature: XllSignature,
    /// 0 and 1 are functions, 2 is a command.
    pub macro_type: i32,
    pub docs: RegistrationDocs,
    pub uses: Cell<u32>,
}

impl Registration {
    pub fn is_live(&self) -> bool {
        self.uses.get() > 0
    }
}

impl Addin {
    pub fn request(&self, request: &Out, serve: Serve<'_>) -> Result<Vec<u8>, String> {
        self.link.request(&request.0, serve)
    }

    pub fn exports(&self, name: &str) -> Result<bool, String> {
        let mut request = Out::default();
        request.u8(0);
        request.name(name);
        let reply = self.request(&request, &mut |_| Vec::new())?;
        Ok(In(&reply).u8()? != 0)
    }

    /// Call a lifecycle export; `None` when the add-in has none of that name.
    fn lifecycle(self: &Rc<Self>, name: &str) -> Result<Option<i32>, String> {
        let mut request = Out::default();
        request.u8(1);
        request.name(name);
        let mut frame = Frame::lifecycle(self);
        let reply = self.request(&request, &mut |call| frame.serve(call))?;
        let mut reply = In(&reply);
        Ok(match reply.u8()? {
            0 => None,
            _ => Some(reply.i32()?),
        })
    }
}

impl PageXll {
    /// Open the add-in behind `link`: its `xlAutoOpen` registers its functions.
    pub fn open(file: &str, link: Rc<dyn AddinLink>) -> Result<Self, String> {
        let addin = Rc::new(Addin { file: file.into(), link, state: RefCell::default() });
        let because = |addin: &Addin| match addin.state.borrow().refusals.first() {
            Some(why) => format!(" ({why})"),
            None => String::new(),
        };
        match addin.lifecycle("xlAutoOpen")? {
            None => Err("It has no xlAutoOpen, so it is not an Excel add-in.".into()),
            Some(0) => Err(format!("Its xlAutoOpen said that it could not start{}.", because(&addin))),
            Some(_) => Ok(Self { addin }),
        }
    }

    /// The functions it has registered, each also under its stored name, `_xll.NAME`.
    pub fn functions(&self) -> Result<CallableTable, String> {
        let mut table = CallableTable::new();
        for registration in self.live().iter().filter(|registration| registration.macro_type != 2) {
            let name = &registration.name;
            let function = Rc::new(PageFunction { addin: self.addin.clone(), registration: registration.clone() });
            let descriptor =
                registration.docs.descriptor(name, format!("xll {}", self.addin.file), &registration.signature);
            table.register_provider(CallableProvider::Xll, None, name, function.clone(), Some(descriptor))?;
            if !name.to_ascii_lowercase().starts_with("_xll.") {
                table.register_provider(CallableProvider::Xll, None, &format!("_xll.{name}"), function, None)?;
            }
        }
        Ok(table)
    }

    /// The names the add-in shows people: not those of its commands and hidden functions.
    pub fn names(&self) -> Vec<String> {
        let functions = self.live();
        functions.iter().filter(|r| r.macro_type == 1).map(|r| r.name.clone()).collect()
    }

    /// What of the add-in a page does not have, for the person who loaded it.
    pub fn notes(&self) -> Vec<String> {
        let live = self.live();
        let mut notes = Vec::new();
        if live.iter().any(|registration| registration.macro_type == 2) {
            notes.push("Its commands cannot be run in a page yet.".into());
        }
        for registration in live.iter().filter(|registration| registration.macro_type != 2) {
            if let Err(why) = crate::function::codes(&registration.signature) {
                notes.push(format!("{} cannot calculate in a page: {why}.", registration.name));
            }
        }
        notes.extend(self.addin.state.borrow().refusals.iter().cloned());
        notes
    }

    /// Run its `xlAutoClose` and withdraw its functions. Returns what went wrong; it is closed either way.
    pub fn close(&self) -> Vec<String> {
        let ended = self.addin.lifecycle("xlAutoClose");
        let mut state = self.addin.state.borrow_mut();
        state.closed = true;
        let mut notes = std::mem::take(&mut state.refusals);
        match ended {
            Ok(Some(0)) => notes.push("Its xlAutoClose reported a failure.".into()),
            Ok(_) => {}
            Err(why) => notes.push(why),
        }
        notes
    }

    /// The registrations that names lead to, in the names' order.
    fn live(&self) -> Vec<Rc<Registration>> {
        let state = self.addin.state.borrow();
        let named = state.names.values().filter_map(|id| state.registrations.get(id));
        named.filter(|registration| registration.is_live()).cloned().collect()
    }
}
