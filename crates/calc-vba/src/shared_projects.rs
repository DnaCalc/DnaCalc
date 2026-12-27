//! References to the macros of another workbook (Tools > References, `References.AddFromFile`): `Tools.Twice(2)`, or
//! `Twice 2` alone, calls the project `Tools` of an add-in.
//!
//! Each project runs in a session of its own. So the project that refers compiles against a stand-in of the other: a source
//! project with the other one's name and modules, that has its constants, enumerations and types, and in place of each public
//! procedure one that opens the other workbook where it is not open and calls the real procedure through `Application.Run`.
//! An argument that the procedure changes has to come back, which `Application.Run` doesn't do. Therefore a project that can be
//! referred to has an entry beside each public procedure ([`with_entries`]), which answers with the arguments too.
//!
//! An object of a class crosses as it is ([`crate::stand_in`]). For the project that refers, such a class is `Object`.

use calc_object_model::Descriptor;
use calcvba_symbol::manifest as sym;
use std::collections::BTreeSet;
use std::fmt::Write;

/// The module with the user-defined types of the projects that this one refers to.
pub(crate) const RECORDS: &str = "CalcVbaRecords";
/// Before the name of a procedure in the name of its entry. The person gets no list with an entry.
pub(crate) const ENTRY: &str = "CalcVbaEntry";
/// The most arguments that a `ParamArray` takes over the border.
const MOST: usize = 20;

/// What another project may know of a workbook's macros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedProject {
    pub name: String,
    /// The workbook, as macros name the file.
    pub path: String,
    /// The standard modules: name and code.
    pub modules: Vec<(String, String)>,
    /// The other modules with code of the project's own: classes, forms, sheets.
    pub classes: Vec<(String, String)>,
}

/// Whether another project can refer to a project of this name in this file. Excel refuses a name that is taken already, and
/// that is `VBAProject` in nearly every workbook, unless somebody named the project.
pub fn may_be_referenced(name: &str, file: &str) -> bool {
    let file = file.to_ascii_lowercase();
    !name.eq_ignore_ascii_case("VBAProject") || file.ends_with(".xlam") || file.ends_with(".xla")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Sub,
    Function,
    Get,
    Let,
    Set,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Plain,
    Variant,
    Object,
    /// A `DefInt` or the like decides.
    Unsaid,
    /// A user-defined type. It fits into no Variant, so it can't cross.
    Record,
}

#[derive(Clone, Debug)]
struct Declared {
    name: String,
    /// The type as declared, with its length for `String * 5`.
    ty: Option<String>,
    class: Class,
    array: bool,
    optional: bool,
    by_val: bool,
    rest: bool,
    default: Option<String>,
}

#[derive(Debug)]
struct Procedure {
    kind: Kind,
    name: String,
    parameters: Vec<Declared>,
    answer: Option<Declared>,
}

#[derive(Default, Debug)]
struct Module {
    private: bool,
    /// Constants, enumerations, types, `Option Base` and the like, as they are written.
    kept: Vec<String>,
    procedures: Vec<Procedure>,
    variables: Vec<Declared>,
}

/// The names of a project's own types.
#[derive(Default)]
struct Names {
    classes: BTreeSet<String>,
    records: BTreeSet<String>,
    enums: BTreeSet<String>,
}

fn starts(line: &str, word: &str) -> bool {
    line.get(..word.len()).is_some_and(|start| start.eq_ignore_ascii_case(word))
        && !line[word.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
}

fn after<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    starts(line, word).then(|| line[word.len()..].trim_start())
}

/// `text` cut at each `mark` that is in no text and in no brackets.
fn cut(text: &str, mark: char) -> Vec<&str> {
    let (mut parts, mut start, mut depth, mut quoted) = (Vec::new(), 0, 0, false);
    for (at, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            _ if c == mark && !quoted && depth == 0 && !text[at..].starts_with(":=") => {
                parts.push(text[start..at].trim());
                start = at + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(text[start..].trim());
    parts
}

/// The statements outside and at the borders of procedures: continued lines joined, comments left out.
fn statements(source: &str) -> Vec<String> {
    let mut joined = String::new();
    let mut out = Vec::new();
    for line in source.lines() {
        let mut quoted = false;
        let end = line.char_indices().find(|(_, c)| {
            quoted ^= *c == '"';
            *c == '\'' && !quoted
        });
        let line = end.map_or(line, |(at, _)| &line[..at]).trim_end();
        if end.is_none() && let Some(part) = line.strip_suffix('_').filter(|part| part.ends_with([' ', '\t'])) {
            joined.push_str(part);
            continue;
        }
        joined.push_str(line);
        let whole = std::mem::take(&mut joined);
        let whole = whole.trim();
        if !starts(whole, "Rem") {
            out.extend(cut(whole, ':').into_iter().filter(|part| !part.is_empty()).map(str::to_owned));
        }
    }
    out
}

fn word(text: &str) -> (&str, &str) {
    let end = text.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(text.len());
    text.split_at(end)
}

/// `name`, its brackets with what is in them where it has some, and what follows.
fn bracketed(text: &str) -> (Option<&str>, &str) {
    let text = text.trim_start();
    if !text.starts_with('(') {
        return (None, text);
    }
    let (mut depth, mut quoted) = (0, false);
    for (at, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return (Some(&text[1..at]), text[at + 1..].trim_start());
                }
            }
            _ => {}
        }
    }
    (None, text)
}

fn is_enumeration(library: &str, name: &str) -> bool {
    Descriptor::get().enumerations(library).iter().any(|own| own.name.eq_ignore_ascii_case(name))
}

/// Whether every project knows the class `name`.
fn is_common(name: &str) -> bool {
    let name = name.rsplit('.').next().unwrap_or(name);
    name.eq_ignore_ascii_case("Object") || name.eq_ignore_ascii_case("Collection")
        || ["Excel", "Office"].iter().any(|library| Descriptor::get().id_in(library, name).is_some())
}

impl Names {
    fn class_of(&self, ty: Option<&str>, unsaid: Class) -> Class {
        let Some(ty) = ty else { return unsaid };
        let plain = ["byte", "integer", "long", "longlong", "longptr", "single", "double", "currency", "date", "boolean", "string"];
        let own = ty.to_ascii_lowercase();
        let last = own.rsplit('.').next().unwrap_or(&own);
        if plain.contains(&own.as_str()) || own.starts_with("string ") || self.enums.contains(last) {
            Class::Plain
        } else if own == "variant" {
            Class::Variant
        } else if self.records.contains(last) {
            Class::Record
        } else if ["Excel", "Office", "VBA"].iter().any(|library| is_enumeration(library, last)) || last.starts_with("vb") {
            Class::Plain
        } else {
            Class::Object
        }
    }

    /// One parameter, variable or, without a name, the answer of a function.
    fn declared(&self, text: &str, unsaid: Class) -> Option<Declared> {
        let (mut rest, mut optional, mut by_val, mut last) = (text.trim(), false, false, false);
        loop {
            if let Some(next) = after(rest, "Optional") {
                (rest, optional) = (next, true);
            } else if let Some(next) = after(rest, "ByVal") {
                (rest, by_val) = (next, true);
            } else if let Some(next) = after(rest, "ByRef").or_else(|| after(rest, "WithEvents")) {
                rest = next;
            } else if let Some(next) = after(rest, "ParamArray") {
                (rest, last) = (next, true);
            } else {
                break;
            }
        }
        let (name, rest) = word(rest);
        let marked = rest.chars().next().and_then(|mark| Some(match mark {
            '%' => "Integer",
            '&' => "Long",
            '^' => "LongLong",
            '!' => "Single",
            '#' => "Double",
            '@' => "Currency",
            '$' => "String",
            _ => return None,
        }));
        let (inside, rest) = bracketed(if marked.is_some() { &rest[1..] } else { rest });
        let mut parts = cut(rest, '=').into_iter();
        let ty = parts.next().and_then(|ty| after(ty, "As")).map(|ty| after(ty, "New").unwrap_or(ty));
        // `As Double()` is the answer of a function.
        let (ty, array) = match ty.and_then(|ty| ty.strip_suffix(')')).and_then(|ty| ty.trim_end().strip_suffix('(')) {
            Some(ty) => (Some(ty.trim_end()), true),
            None => (ty.or(marked), inside.is_some()),
        };
        let default = parts.next().map(str::to_owned);
        let class = self.class_of(ty, unsaid);
        Some(Declared { name: name.to_owned(), ty: ty.map(str::to_owned), class, array, optional, by_val, rest: last, default })
    }

    fn read(&self, source: &str) -> Module {
        let constants = calcvba_symbol::cond_comp::predefined_cc_constants();
        let source = calcvba_symbol::cond_comp::preprocess(source, &constants).unwrap_or_else(|_| source.to_owned());
        let mut own = Module::default();
        let mut unsaid = Class::Variant;
        let mut within: Option<&str> = None;
        let mut block: Option<(&str, String, bool)> = None;
        for line in statements(&source) {
            let line = line.as_str();
            if let Some(end) = within {
                if after(line, "End").is_some_and(|what| starts(what, end)) {
                    within = None;
                }
                continue;
            }
            if let Some((end, text, _)) = &mut block {
                let _ = writeln!(text, "{line}");
                if after(line, "End").is_some_and(|what| starts(what, end)) {
                    own.kept.extend(block.take().map(|(_, text, _)| text));
                }
                continue;
            }
            if let Some(what) = after(line, "Option") {
                own.private |= starts(what, "Private");
                if starts(what, "Base") {
                    own.kept.push(format!("{line}\n"));
                }
                continue;
            }
            if ["DefBool", "DefByte", "DefInt", "DefLng", "DefLngLng", "DefLngPtr", "DefCur", "DefSng", "DefDbl", "DefDate", "DefStr", "DefObj", "DefVar"]
                .iter().any(|word| starts(line, word))
            {
                unsaid = Class::Unsaid;
                own.kept.push(format!("{line}\n"));
                continue;
            }
            let public = after(line, "Public").or_else(|| after(line, "Global"));
            let private = after(line, "Private").or_else(|| after(line, "Friend"));
            let rest = public.or(private).unwrap_or(line);
            if after(rest, "Const").is_some() {
                own.kept.push(format!("{line}\n"));
                continue;
            }
            if let Some(end) = ["Enum", "Type"].into_iter().find(|word| starts(rest, word)) {
                block = Some((end, format!("{line}\n"), public.is_some()));
                continue;
            }
            if after(rest, "Declare").is_some() {
                if private.is_none() {
                    own.kept.push(format!("{line}\n"));
                }
                continue;
            }
            if after(rest, "Event").is_some() || after(rest, "Implements").is_some() || after(rest, "Attribute").is_some() {
                continue;
            }
            let rest = after(rest, "Static").unwrap_or(rest);
            let begun = after(rest, "Sub").map(|name| (Kind::Sub, name, "Sub"))
                .or_else(|| after(rest, "Function").map(|name| (Kind::Function, name, "Function")))
                .or_else(|| {
                    let what = after(rest, "Property")?;
                    let kinds = [("Get", Kind::Get), ("Let", Kind::Let), ("Set", Kind::Set)];
                    kinds.into_iter().find_map(|(word, kind)| Some((kind, after(what, word)?, "Property")))
                });
            if let Some((kind, rest, end)) = begun {
                within = Some(end);
                if private.is_some() {
                    continue;
                }
                let (name, rest) = word(rest);
                let mark = rest.chars().next().filter(|mark| "%&^!#@$".contains(*mark));
                let (inside, rest) = bracketed(if mark.is_some() { &rest[1..] } else { rest });
                let parameters = cut(inside.unwrap_or_default(), ',').into_iter().filter(|own| !own.is_empty())
                    .filter_map(|own| self.declared(own, unsaid)).collect();
                let answer = matches!(kind, Kind::Function | Kind::Get)
                    .then(|| self.declared(&format!("{name}{} {rest}", mark.map(String::from).unwrap_or_default()), unsaid)).flatten();
                own.procedures.push(Procedure { kind, name: name.to_owned(), parameters, answer });
                continue;
            }
            if let Some(variables) = public {
                own.variables.extend(cut(variables, ',').into_iter().filter_map(|own| self.declared(own, unsaid)).filter(|own| !own.name.is_empty()));
            }
        }
        own
    }

    fn of(project: &SharedProject) -> Names {
        let lower = |name: &str| name.to_ascii_lowercase();
        let mut names = Names { classes: project.classes.iter().map(|(name, _)| lower(name)).collect(), ..Names::default() };
        for (_, source) in project.modules.iter().chain(&project.classes) {
            names.add_types(source);
        }
        names
    }

    fn add_types(&mut self, source: &str) {
        for line in statements(source) {
            let rest = after(&line, "Public").or_else(|| after(&line, "Private")).unwrap_or(&line);
            if let Some(name) = after(rest, "Type") {
                self.records.insert(word(name).0.to_ascii_lowercase());
            } else if let Some(name) = after(rest, "Enum") {
                self.enums.insert(word(name).0.to_ascii_lowercase());
            }
        }
    }
}

impl Declared {
    fn crosses(&self) -> bool {
        self.class != Class::Record
    }

    fn with_type(&self, brackets: &str) -> String {
        let ty = self.ty.as_ref().map(|ty| format!(" As {ty}")).unwrap_or_default();
        format!("{}{brackets}{ty}", self.name)
    }

    /// As a parameter of the entry: what the procedure itself declares.
    fn of_entry(&self) -> String {
        let default = self.default.as_ref().map(|value| format!(" = {value}")).unwrap_or_default();
        format!("{}{}{default}", if self.optional { "Optional " } else { "" }, self.with_type(if self.array { "()" } else { "" }))
    }

    /// As a parameter of the stand-in. What a caller left out is left out of the call too, for which it must be a Variant.
    fn of_stand_in(&self) -> String {
        if self.rest {
            format!("ParamArray {}() As Variant", self.name)
        } else if self.optional && !self.array {
            format!("Optional {}{} As Variant", if self.by_val { "ByVal " } else { "" }, self.name)
        } else {
            let by_val = if self.by_val && !self.array { "ByVal " } else { "" };
            let own = Declared { ty: self.known("Variant"), ..self.clone() };
            format!("{by_val}{}", own.with_type(if self.array { "()" } else { "" }))
        }
    }

    /// The type for the stand-in, which knows Excel's libraries and nothing else that the project refers to.
    fn known(&self, other: &str) -> Option<String> {
        self.ty.as_ref().map(|ty| if self.class == Class::Object && !is_common(ty) { other.to_owned() } else { ty.clone() })
    }

    /// The statement that gives `target` the value of `from`, an element of an answer.
    fn assign(&self, target: &str, from: &str) -> String {
        match self.class {
            Class::Object if !self.array => format!("Set {target} = {from}"),
            Class::Variant if !self.array => format!("If IsObject({from}) Then Set {target} = {from} Else {target} = {from}"),
            _ => format!("{target} = {from}"),
        }
    }
}

impl Procedure {
    fn crosses(&self) -> bool {
        self.parameters.iter().chain(&self.answer).all(Declared::crosses)
    }

    /// The name of the entry. A procedure that takes any number of arguments has none, and is called itself.
    fn entry(&self) -> Option<String> {
        let kind = match self.kind {
            Kind::Sub | Kind::Function => "",
            Kind::Get => "Get",
            Kind::Let => "Let",
            Kind::Set => "Set",
        };
        (!self.parameters.iter().any(|own| own.rest)).then(|| format!("{ENTRY}{kind}_{}", self.name))
    }

    fn names(&self) -> Vec<&str> {
        self.parameters.iter().map(|own| own.name.as_str()).collect()
    }

    fn write_entry(&self, out: &mut String) {
        let Some(entry) = self.entry().filter(|_| self.crosses()) else { return };
        let names = self.names();
        let name = &self.name;
        let declared: Vec<_> = self.parameters.iter().map(Declared::of_entry).collect();
        let _ = writeln!(out, "Public Function {entry}({}) As Variant\nDim CalcVbaAnswer As Variant", declared.join(", "));
        let given = |names: &[&str]| if names.is_empty() { String::new() } else { format!("({})", names.join(", ")) };
        let call = match self.kind {
            Kind::Function | Kind::Get => format!("CalcVbaAnswer = VBA.Array({name}{})", given(&names)),
            Kind::Sub => format!("{name} {}\nCalcVbaAnswer = VBA.Array(Empty)", names.join(", ")),
            Kind::Let | Kind::Set => {
                let (value, indexes) = names.split_last().map_or(("Empty", &[][..]), |(value, indexes)| (*value, indexes));
                let set = if self.kind == Kind::Set { "Set " } else { "" };
                format!("{set}{name}{} = {value}\nCalcVbaAnswer = VBA.Array(Empty)", given(indexes))
            }
        };
        let answers: String = names.iter().map(|name| format!(", {name}")).collect();
        let _ = writeln!(out, "{call}\n{entry} = VBA.Array(CalcVbaAnswer(0){answers})\nEnd Function");
    }

    fn write_stand_in(&self, module: &str, out: &mut String) {
        let (what, end) = match self.kind {
            Kind::Sub => ("Sub", "Sub"),
            Kind::Function => ("Function", "Function"),
            Kind::Get => ("Property Get", "Property"),
            Kind::Let => ("Property Let", "Property"),
            Kind::Set => ("Property Set", "Property"),
        };
        let declared: Vec<_> = self.parameters.iter().map(Declared::of_stand_in).collect();
        let answer = self.answer.as_ref();
        let ty = answer.and_then(|own| own.known("Object").map(|ty| format!(" As {ty}{}", if own.array { "()" } else { "" }))).unwrap_or_default();
        let name = &self.name;
        let _ = writeln!(out, "Public {what} {name}({}){ty}", declared.join(", "));
        if !self.crosses() {
            let _ = writeln!(
                out, "Err.Raise 13, , \"{name} takes or returns a user-defined type, which DNA Calc can't hand to another project\"\nEnd {end}",
            );
            return;
        }
        let _ = writeln!(out, "Dim CalcVbaAnswer As Variant");
        let entry = self.entry();
        let target = format!("CalcVbaBook() & \"{module}.{}\"", entry.as_deref().unwrap_or(name));
        let run = |names: &[String]| {
            let names: String = names.iter().map(|name| format!(", {name}")).collect();
            format!("Application.Run({target}{names})")
        };
        let mut names: Vec<_> = self.names().into_iter().map(str::to_owned).collect();
        if entry.is_none() {
            let rest = names.pop().unwrap_or_default();
            let _ = writeln!(out, "Select Case UBound({rest})\nCase -1: CalcVbaAnswer = VBA.Array({})", run(&names));
            for count in 0..MOST {
                names.push(format!("{rest}({count})"));
                let _ = writeln!(out, "Case {count}: CalcVbaAnswer = VBA.Array({})", run(&names));
            }
            let _ = writeln!(out, "Case Else: Err.Raise 450\nEnd Select");
        } else {
            let _ = writeln!(out, "CalcVbaAnswer = {}", run(&names));
            for (at, own) in self.parameters.iter().enumerate().filter(|(_, own)| !own.by_val) {
                let from = format!("CalcVbaAnswer({})", at + 1);
                if own.optional && !own.array {
                    let own = Declared { class: Class::Variant, ..own.clone() };
                    let _ = writeln!(out, "If Not IsMissing({0}) Then\n{1}\nEnd If", own.name, own.assign(&own.name, &from));
                } else {
                    let _ = writeln!(out, "{}", own.assign(&own.name, &from));
                }
            }
        }
        if let Some(own) = answer {
            let _ = writeln!(out, "{}", own.assign(name, "CalcVbaAnswer(0)"));
        }
        let _ = writeln!(out, "End {end}");
    }
}

/// A public variable of a module as the properties that read and change it.
fn as_properties(own: &Declared) -> Vec<Procedure> {
    if !own.crosses() {
        return Vec::new();
    }
    let value = |ty: Option<String>, class, array| Declared {
        name: own.name.clone(), ty, class, array, optional: false, by_val: false, rest: false, default: None,
    };
    let whole = if own.array { value(Some("Variant".into()), Class::Variant, false) } else { value(own.ty.clone(), own.class, false) };
    let change = |kind| Procedure {
        kind, name: own.name.clone(), parameters: vec![Declared { name: "CalcVbaValue".into(), by_val: true, ..whole.clone() }], answer: None,
    };
    let mut out = vec![Procedure { kind: Kind::Get, name: own.name.clone(), parameters: Vec::new(), answer: Some(whole.clone()) }];
    match own.class {
        _ if own.array => {}
        Class::Object => out.push(change(Kind::Set)),
        Class::Variant => out.extend([change(Kind::Let), change(Kind::Set)]),
        _ => out.push(change(Kind::Let)),
    }
    out
}

/// The entries of the standard module `source`, one of `sources`, which stand after its code.
pub(crate) fn with_entries(source: &str, sources: &[&str]) -> String {
    let mut names = Names::default();
    sources.iter().for_each(|source| names.add_types(source));
    let own = names.read(source);
    let mut out = String::new();
    if !own.private {
        own.procedures.iter().for_each(|procedure| procedure.write_entry(&mut out));
        own.variables.iter().flat_map(as_properties).for_each(|procedure| procedure.write_entry(&mut out));
    }
    crate::calcforms::own_lines(&out)
}

impl SharedProject {
    /// The reference to this project.
    pub(crate) fn reference(&self) -> sym::ProjectReference {
        sym::ProjectReference::Project { referenced_project_name: self.name.clone() }
    }

    /// The stand-in that a project which refers to this one compiles against. `references` are Excel's libraries.
    pub(crate) fn stand_in(&self, references: Vec<sym::ProjectReference>) -> sym::SymbolProjectManifest {
        let names = Names::of(self);
        let unit = |name: &str, source: String| sym::ModuleUnit {
            module_name: name.into(),
            module_kind: sym::ModuleKind::Procedural,
            attributes: sym::ModuleAttributes::named(name),
            source: format!("Attribute VB_Name = \"{name}\"\n{}", self.without_classes(&source)),
        };
        let mut modules: Vec<_> = self.modules.iter().filter_map(|(name, source)| {
            let own = names.read(source);
            if own.private {
                return None;
            }
            let mut out: String = own.kept.concat();
            own.variables.iter().flat_map(as_properties).for_each(|procedure| procedure.write_stand_in(name, &mut out));
            own.procedures.iter().for_each(|procedure| procedure.write_stand_in(name, &mut out));
            Some(unit(name, out))
        }).collect();
        // The enumerations and types that classes declare, and what opens the workbook.
        let mut common: String = self.classes.iter().flat_map(|(_, source)| names.read(source).kept)
            .filter(|kept| starts(kept, "Enum") || starts(kept, "Type") || starts(kept, "Public")).collect();
        let path = self.path.replace('"', "\"\"");
        let file = self.path.rsplit(['\\', '/']).next().unwrap_or(&self.path).replace('"', "\"\"");
        let _ = write!(common, "\
Public Function CalcVbaBook() As String
Dim Book As Object, Before As Object
On Error Resume Next
Set Book = Application.Workbooks(\"{file}\")
On Error GoTo 0
If Book Is Nothing Then
Set Before = Application.ActiveWorkbook
Set Book = Application.Workbooks.Open(\"{path}\")
If Not Before Is Nothing Then Before.Activate
End If
CalcVbaBook = \"'{}'!\"
End Function
", file.replace('\'', "''"));
        modules.push(unit("CalcVbaReference", common));
        sym::SymbolProjectManifest {
            project_name: self.name.clone(),
            project_kind: sym::ProjectKind::Library,
            modules,
            references,
            reference_projects: Vec::new(),
            conditional_constants: Default::default(),
            conditional_compilation_target: Default::default(),
            codepage: None,
        }
    }

    /// `source` with `As Object` for each class of this project.
    fn without_classes(&self, source: &str) -> String {
        self.with_objects(source, &BTreeSet::new(), &[])
    }

    /// The user-defined types that this project's modules make public, but for those that a project with the modules
    /// `sources` has itself: the name of each, and its declaration.
    pub(crate) fn records(&self, sources: &[&str]) -> Vec<(String, String)> {
        let mut own = Names::default();
        sources.iter().for_each(|source| own.add_types(source));
        let names = Names::of(self);
        let mut out: Vec<(String, String)> = Vec::new();
        for (_, source) in &self.modules {
            for kept in names.read(source).kept {
                let Some(name) = after(kept.strip_prefix("Public ").unwrap_or(&kept), "Type").map(|rest| word(rest).0.to_owned()) else { continue };
                if !own.records.contains(&name.to_ascii_lowercase()) && !out.iter().any(|(other, _)| other.eq_ignore_ascii_case(&name)) {
                    out.push((name, self.without_classes(&kept)));
                }
            }
        }
        out
    }

    /// `source`, a module of a project that refers to this one and has types named `own` (in lower case) itself, with
    /// `As Object` for each class of this project, and without this project's name before its user-defined types `records`.
    pub(crate) fn with_objects(&self, source: &str, own: &BTreeSet<String>, records: &[(String, String)]) -> String {
        let is_class = |name: &str, qualified: bool| {
            (qualified || !own.contains(&name.to_ascii_lowercase())) && self.classes.iter().any(|(class, _)| class.eq_ignore_ascii_case(name))
        };
        let mut out = String::with_capacity(source.len());
        for line in source.split_inclusive('\n') {
            let (mut at, mut quoted) = (0, false);
            while let Some(c) = line[at..].chars().next() {
                if c == '\'' && !quoted {
                    out.push_str(&line[at..]);
                    break;
                }
                quoted ^= c == '"';
                let begins = !quoted && !line[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
                if begins && let Some(rest) = after(&line[at..], "As") {
                    let (first, more) = word(rest);
                    let (name, qualified, more) = match more.strip_prefix('.').filter(|_| first.eq_ignore_ascii_case(&self.name)) {
                        Some(more) => (word(more).0, true, word(more).1),
                        None => (first, false, more),
                    };
                    if !more.starts_with('.') && is_class(name, qualified) {
                        out.push_str("As Object");
                        at = line.len() - more.len();
                        continue;
                    }
                    if qualified && records.iter().any(|(own, _)| own.eq_ignore_ascii_case(name)) {
                        out.push_str("As ");
                        at = line.len() - more.len() - name.len();
                        continue;
                    }
                }
                out.push(c);
                at += c.len_utf8();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared(source: &str) -> SharedProject {
        SharedProject {
            name: "Tools".into(),
            path: r"C:\Add-ins\Tools.xlam".into(),
            modules: vec![("Module1".into(), source.into())],
            classes: vec![("Thing".into(), "Public Enum Shade\n Dark\nEnd Enum\nPublic Sub Go()\nEnd Sub\n".into())],
        }
    }

    #[test]
    fn a_stand_in_has_what_is_public() {
        let project = shared(
            "Option Explicit\nPrivate Const Least = 2 ' two\nPublic Const Most As Long = _\n  Least + 5\nPublic Total&, List(3) As String\n\
             Private Hidden As Long\nSub Add(ByVal A As Long, B, Optional C As String = \"a, b\")\n Dim X: X = 1\nEnd Sub\n\
             Private Function No()\nEnd Function\nPublic Function Made(ParamArray P()) As Thing: End Function\n",
        );
        let made = project.stand_in(Vec::new());
        let source = &made.modules[0].source;
        for part in [
            "Public Const Most As Long =   Least + 5\n",
            "Public Sub Add(ByVal A As Long, B, Optional C As Variant)\n",
            "Application.Run(CalcVbaBook() & \"Module1.CalcVbaEntry_Add\", A, B, C)",
            "Public Function Made(ParamArray P() As Variant) As Object\n",
            "Public Property Get Total() As Long\n",
            "Public Property Get List() As Variant\n",
        ] {
            assert!(source.contains(part), "{part}\n{source}");
        }
        assert!(!source.contains("Hidden") && !source.contains("No("), "{source}");
        assert!(made.modules[1].source.contains("Dark"));
        // A module with Option Private Module is not there for other projects.
        let made = shared("Option Private Module\nPublic Total As Long\n").stand_in(Vec::new());
        assert_eq!(made.modules.iter().map(|module| module.module_name.as_str()).collect::<Vec<_>>(), ["CalcVbaReference"]);
        let entries = with_entries(&project.modules[0].1, &[&project.modules[0].1]);
        assert!(entries.contains("Function CalcVbaEntry_Add(A As Long, B, Optional C As String = \"a, b\") As Variant"), "{entries}");
    }

    #[test]
    fn a_class_of_the_other_project_is_an_object() {
        let project = shared("");
        let own = BTreeSet::new();
        assert_eq!(project.with_objects("Dim T As Thing, U As Tools.Thing ' As Thing\n", &own, &[]), "Dim T As Object, U As Object ' As Thing\n");
        assert_eq!(project.with_objects("X = \"As Thing\": Dim T As Things\n", &own, &[]), "X = \"As Thing\": Dim T As Things\n");
        let own = BTreeSet::from(["thing".to_owned()]);
        assert_eq!(project.with_objects("Dim T As Thing, U As Tools.Thing", &own, &[]), "Dim T As Thing, U As Object");
    }
}
