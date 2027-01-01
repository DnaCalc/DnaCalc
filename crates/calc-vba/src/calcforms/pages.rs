//! The pages of a form's MultiPage as its members.
use super::{ControlKind, FormDesign};
use calcvba_syntax::{SyntaxKind, lexer::tokenize};
use std::collections::{BTreeMap, BTreeSet};

/// A module of the project, as [`pages_by_name`] reads it.
pub struct PageModule<'a> {
    pub name: &'a str,
    pub form: bool,
    /// Its public variables are known by their bare names in every module.
    pub standard: bool,
    pub source: &'a str,
}

/// Declared names with the last part of their type, in lower case. Without a type it is empty.
type Names = BTreeMap<String, String>;

/// Where a name before `.MultiPage1` leads.
#[derive(Clone)]
enum Owner {
    Form(String),
    /// The MultiPage of that name on the form, or on any form where the code doesn't tell which.
    Book(Option<String>, String),
    /// An object of another class.
    Other,
    /// The code doesn't tell.
    Unknown,
}

struct Token<'a> {
    at: usize,
    text: &'a str,
    /// It follows a line break in the statement.
    continued: bool,
}

impl Token<'_> {
    fn is(&self, word: &str) -> bool {
        self.text.eq_ignore_ascii_case(word)
    }

    fn is_name(&self) -> bool {
        self.text.starts_with(|letter: char| letter.is_alphabetic())
    }

    fn joins(&self, next: &Token) -> bool {
        self.at + self.text.len() == next.at
    }
}

/// `MultiPage1.Page1` as `MultiPage1.Pages("Page1")`, in the sources of `modules`. The type that Excel makes for a form's
/// MultiPage has a member for each page. The class of a MultiPage is one for all forms here, and the page's name would be
/// no member of it. Another object can have the control's name, so the name must lead to a form with that MultiPage.
pub fn pages_by_name<'d>(modules: &[PageModule], designs: impl IntoIterator<Item = (&'d String, &'d FormDesign)>) -> Vec<String> {
    let mut pages = BTreeSet::new();
    for (form, design) in designs {
        for book in design.saved.controls.iter().filter(|own| own.kind == ControlKind::MultiPage) {
            pages.extend(book.pages.iter().map(|page| [form, &book.name, &page.name].map(|name| name.to_lowercase())));
        }
    }
    if pages.is_empty() {
        return modules.iter().map(|module| module.source.to_owned()).collect();
    }
    let forms: BTreeSet<_> = modules.iter().filter(|module| module.form).map(|module| module.name.to_lowercase()).collect();
    let mut public = Names::new();
    let declared: Vec<_> = modules.iter().map(|module| {
        let (own, others) = module_names(module.source);
        if module.standard {
            public.extend(others);
        }
        own
    }).collect();
    modules.iter().zip(declared).map(|(module, declared)| {
        let scope = Scope { module: module.name.to_lowercase(), form: module.form, forms: &forms, public: &public, declared, locals: Names::new(), withs: vec![] };
        scope.rewrite(module.source, &pages)
    }).collect()
}

struct Scope<'a> {
    module: String,
    form: bool,
    forms: &'a BTreeSet<String>,
    public: &'a Names,
    declared: Names,
    locals: Names,
    withs: Vec<Owner>,
}

impl Scope<'_> {
    fn rewrite(mut self, source: &str, pages: &BTreeSet<[String; 3]>) -> String {
        let mut out = String::new();
        let mut from = 0;
        for line in statements(source) {
            match procedure_part(&line) {
                Part::Begins(names) => self.locals = names,
                Part::Ends => {
                    self.locals.clear();
                    self.withs.clear();
                }
                Part::Declares(names, _) => self.locals.extend(names),
                Part::Other => {}
            }
            let ends_with = line.len() == 2 && line[0].is("End") && line[1].is("With");
            if ends_with {
                self.withs.pop();
            }
            for at in 1..line.len() {
                let [dot, page] = &line[at - 1..=at] else { continue };
                // `.Page1` of a `With MultiPage1`.
                let first = !line[..at - 1].last().is_some_and(|end| end.joins(dot) && (end.is_name() || matches!(end.text, ")" | "]")));
                if first && !dot.continued && dot.text == "." && dot.joins(page)
                    && let Some(Owner::Book(form, book)) = self.withs.last()
                    && pages.iter().any(|[own, name, member]| form.as_ref().is_none_or(|form| form == own) && name == book && page.text.to_lowercase() == *member)
                {
                    out.push_str(&source[from..page.at]);
                    out.push_str(&format!("Pages(\"{}\")", page.text));
                    from = page.at + page.text.len();
                }
                if at < 2 {
                    continue;
                }
                let book = &line[at - 2];
                if dot.text != "." || !book.is_name() || !page.is_name() || !book.joins(dot) || !dot.joins(page) {
                    continue;
                }
                let (name, member) = (book.text.to_lowercase(), page.text.to_lowercase());
                let own = match self.before(&line, at - 2, &name) {
                    Owner::Form(form) => pages.contains(&[form, name, member]),
                    Owner::Unknown => pages.iter().any(|[_, book, page]| *book == name && *page == member),
                    Owner::Book(..) | Owner::Other => false,
                };
                if own {
                    out.push_str(&source[from..page.at]);
                    out.push_str(&format!("Pages(\"{}\")", page.text));
                    from = page.at + page.text.len();
                }
            }
            if line.first().is_some_and(|first| first.is("With")) {
                let last = line.len() - 1;
                let name = line[last].text.to_lowercase();
                let owner = match self.before(&line, last, &name) {
                    Owner::Form(form) if pages.iter().any(|[own, book, _]| *own == form && *book == name) => Owner::Book(Some(form), name),
                    Owner::Unknown if last > 1 && pages.iter().any(|[_, book, _]| *book == name) => Owner::Book(None, name),
                    _ => self.leads_to(&line, last),
                };
                self.withs.push(owner);
            }
        }
        out + &source[from..]
    }

    /// Whose member the name at `at` is.
    fn before(&self, line: &[Token], at: usize, name: &str) -> Owner {
        let dot = at.checked_sub(1).map(|dot| &line[dot]).filter(|dot| matches!(dot.text, "." | "!"));
        let Some(dot) = dot.filter(|dot| dot.joins(&line[at])) else {
            // A control needs its form before it, except in the form's own code.
            return if self.form && !self.locals.contains_key(name) { Owner::Form(self.module.clone()) } else { Owner::Other };
        };
        match at.checked_sub(2) {
            Some(whole) if line[whole].joins(dot) => self.leads_to(line, whole),
            _ if dot.continued => Owner::Unknown,
            _ => self.withs.last().cloned().unwrap_or(Owner::Unknown),
        }
    }

    /// What the expression is that ends with the token at `at`.
    fn leads_to(&self, line: &[Token], at: usize) -> Owner {
        let name = line[at].text.to_lowercase();
        let member = at > 0 && matches!(line[at - 1].text, "." | "!");
        if !member {
            if name == "me" {
                return if self.form { Owner::Form(self.module.clone()) } else { Owner::Other };
            }
            if let Some(class) = [&self.locals, &self.declared, self.public].into_iter().find_map(|names| names.get(&name)) {
                return match class.as_str() {
                    "" | "object" | "variant" | "userform" => Owner::Unknown,
                    class if self.forms.contains(class) => Owner::Form(class.to_owned()),
                    _ => Owner::Other,
                };
            }
        }
        if self.forms.contains(&name) { Owner::Form(name) } else { Owner::Unknown }
    }
}

/// The names that a module declares outside its procedures: all of them, and those that other modules see.
fn module_names(source: &str) -> (Names, Names) {
    let (mut own, mut public) = (Names::new(), Names::new());
    let mut inside = false;
    for line in statements(source) {
        match procedure_part(&line) {
            Part::Begins(_) => inside = true,
            Part::Ends => inside = false,
            Part::Declares(names, seen) if !inside => {
                if seen {
                    public.extend(names.clone());
                }
                own.extend(names);
            }
            Part::Declares(..) | Part::Other => {}
        }
    }
    (own, public)
}

fn statements(source: &str) -> Vec<Vec<Token<'_>>> {
    let mut lines = vec![vec![]];
    let mut at = 0;
    let mut continued = false;
    for (kind, text) in tokenize(source) {
        match kind {
            SyntaxKind::Newline => lines.push(vec![]),
            _ if text == ":" => lines.push(vec![]),
            SyntaxKind::LineContinuation => continued = true,
            SyntaxKind::Whitespace | SyntaxKind::Comment | SyntaxKind::Eof => {}
            _ => {
                lines.last_mut().expect("a first line").push(Token { at, text, continued });
                continued = false;
            }
        }
        at += text.len();
    }
    lines
}

enum Part {
    /// A procedure with its parameters.
    Begins(Names),
    Ends,
    /// Names, and whether other modules see them.
    Declares(Names, bool),
    Other,
}

fn procedure_part(line: &[Token]) -> Part {
    let is_one = |token: &Token, words: &[&str]| words.iter().any(|word| token.is(word));
    if let [end, what, ..] = line && end.is("End") {
        return if is_one(what, &["Sub", "Function", "Property"]) { Part::Ends } else { Part::Other };
    }
    let start = line.iter().take_while(|token| is_one(token, &["Private", "Public", "Global", "Friend", "Static", "Dim", "ReDim", "Preserve", "Const"])).count();
    let Some(first) = line.get(start) else { return Part::Other };
    if is_one(first, &["Sub", "Function", "Property"]) {
        let open = line.iter().position(|token| token.text == "(").unwrap_or(line.len());
        let close = line.iter().rposition(|token| token.text == ")").unwrap_or(line.len());
        return Part::Begins(names(line.get(open + 1..close).unwrap_or_default()));
    }
    if start == 0 || is_one(first, &["Type", "Enum", "Event", "Declare"]) {
        return Part::Other;
    }
    let seen = is_one(&line[0], &["Public", "Global"]);
    Part::Declares(names(&line[start..]), seen)
}

/// `A, B(1 To 2) As Long, ByVal C As New Letters`.
fn names(list: &[Token]) -> Names {
    let mut depth = 0;
    let parts = list.split(|token| {
        depth += match token.text { "(" => 1, ")" => -1, _ => 0 };
        depth == 0 && token.text == ","
    });
    parts.filter_map(|part| {
        let modifiers = ["Optional", "ByVal", "ByRef", "ParamArray", "WithEvents"];
        let name = part.iter().find(|token| !modifiers.iter().any(|word| token.is(word)))?;
        let class = part.iter().position(|token| token.is("As")).map_or("", |at| {
            let mut class = part[at + 1..].iter().skip_while(|token| token.is("New"));
            let mut last = class.next().map_or("", |token| token.text);
            while class.next().is_some_and(|token| token.text == ".") {
                last = class.next().map_or("", |token| token.text);
            }
            last
        });
        Some((name.text.to_lowercase(), class.to_lowercase()))
    }).collect()
}
