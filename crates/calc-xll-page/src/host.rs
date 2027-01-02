use crate::callbacks::Frame;
use crate::function::PageFunction;
use crate::wire::{In, Out};
use crate::{AddinLink, MacroWorkbook, Serve};
use calc_fml::{CallableProvider, CallableTable};
use calc_value::{CalcValue, WorksheetErrorCode, fold_workbook_name};
use calc_xll_values::{AddinRibbon, RegistrationDocs, RibbonText, SheetMap, ToldDescriptions, XllSignature, normalize_return};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// One loaded add-in. Its functions stay callable until [`PageXll::close`]; after that they are `#NAME?`.
pub struct PageXll {
    addin: Rc<Addin>,
    /// What it said of its functions when asked.
    told: RefCell<ToldDescriptions>,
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
    /// The values the add-in gave names of its own (`SET.NAME`), which no workbook shows.
    pub defined: BTreeMap<String, CalcValue>,
    pub sheets: SheetMap,
    /// Why calls of the add-in were refused outside a formula.
    pub refusals: Vec<String>,
    pub closed: bool,
    /// The asynchronous calls that have not returned.
    pub waiting: BTreeSet<u64>,
    /// What it has on the ribbon.
    pub ribbon: AddinRibbon,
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

impl std::fmt::Debug for Addin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Addin").field("file", &self.file).finish_non_exhaustive()
    }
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
            Some(_) => Ok(Self { addin, told: RefCell::default() }),
        }
    }

    /// The functions it has registered, each also under its stored name, `_xll.NAME`.
    pub fn functions(&self) -> Result<CallableTable, String> {
        let mut table = CallableTable::new();
        for registration in self.live().iter().filter(|registration| registration.macro_type != 2) {
            let name = &registration.name;
            let function = Rc::new(PageFunction { addin: self.addin.clone(), registration: registration.clone() });
            let mut descriptor =
                registration.docs.descriptor(name, format!("xll {}", self.addin.file), &registration.signature);
            descriptor.hidden = registration.macro_type == 0;
            table.register_provider(CallableProvider::Xll, None, name, function.clone(), Some(descriptor))?;
            if !name.to_ascii_lowercase().starts_with("_xll.") {
                table.register_provider(CallableProvider::Xll, None, &format!("_xll.{name}"), function, None)?;
            }
        }
        table.document(&self.ask_for_descriptions());
        Ok(table)
    }

    /// What the add-in says of its functions beyond `xlfRegister`, where ExcelDna.IntelliSense asks for it too.
    fn ask_for_descriptions(&self) -> Vec<calc_fml::CallableDocs> {
        let live = self.live();
        let mut told = self.told.borrow_mut();
        for registration in live.iter().filter(|registration| calc_xll_values::is_registration_info(&registration.name)) {
            let before = self.addin.state.borrow().refusals.len();
            if let Ok(answer) = crate::function::invoke(&self.addin, registration, &[told.question()], None) {
                told.take(&answer);
            }
            // The person who loads it did not ask this.
            self.addin.state.borrow_mut().refusals.truncate(before);
        }
        told.of(|_| true)
    }

    /// The names the add-in shows people: not those of its commands and hidden functions.
    pub fn names(&self) -> Vec<String> {
        let functions = self.live();
        functions.iter().filter(|r| r.macro_type == 1).map(|r| r.name.clone()).collect()
    }

    /// The names of its commands: the macros that a person can run.
    pub fn commands(&self) -> Vec<String> {
        let live = self.live();
        live.iter().filter(|registration| registration.macro_type == 2).map(|registration| registration.name.clone()).collect()
    }

    /// Run a command on `workbook`.
    pub fn run(&self, command: &str, workbook: &dyn MacroWorkbook) -> Result<(), String> {
        let wanted = fold_workbook_name(command);
        let live = self.live();
        let registration = live
            .iter()
            .find(|registration| registration.macro_type == 2 && fold_workbook_name(&registration.name) == wanted)
            .ok_or_else(|| format!("The add-in has no command {command}."))?;
        crate::function::run(&self.addin, registration, workbook)
    }

    /// What the add-in has on the ribbon.
    pub fn ribbon(&self) -> Vec<RibbonText> {
        self.addin.state.borrow().ribbon.texts()
    }

    /// Keep what the person did on its ribbon, for the command that hears of it.
    pub fn tell_ribbon(&self, event: String) {
        self.addin.state.borrow_mut().ribbon.tell(event);
    }

    /// What of the add-in a page does not have, for the person who loaded it.
    pub fn notes(&self) -> Vec<String> {
        let live = self.live();
        let mut notes = Vec::new();
        for registration in live.iter() {
            if let Err(why) = crate::function::codes(&registration.signature) {
                let what = if registration.macro_type == 2 { "run" } else { "calculate" };
                notes.push(format!("{} cannot {what} in a page: {why}.", registration.name));
            }
        }
        notes.extend(self.addin.state.borrow().refusals.iter().cloned());
        notes
    }

    /// The asynchronous calls that ended since the last time, by the request their formulas wait for. One
    /// without a usable value is `#VALUE!`, and so are those of an add-in that was stopped. A call that no
    /// formula waits for any more is not among them.
    pub fn take_settled(&self) -> Vec<(u64, CalcValue)> {
        let settled = self.addin.link.take_settled();
        let mut state = self.addin.state.borrow_mut();
        let failed = || CalcValue::error(WorksheetErrorCode::Value);
        let mut results = Vec::new();
        for (request, reply) in settled {
            if state.waiting.remove(&request) {
                let value = reply.and_then(|reply| In(&reply).operand(&state.sheets, None)?.value);
                results.push((request, value.map_or_else(|_| failed(), normalize_return)));
            }
        }
        if self.addin.link.ended() {
            results.extend(std::mem::take(&mut state.waiting).into_iter().map(|request| (request, failed())));
        }
        results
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
