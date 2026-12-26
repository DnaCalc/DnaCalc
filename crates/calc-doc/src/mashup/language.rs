//! What the formula of a query looks like in its language, after the grammar of the Power Query M specification. The
//! texts of all queries stand in one section, so one that can't be read makes all of them unreadable to Excel: such a
//! text is held as `#!"…"` instead. Nothing here computes one.

/// The names that `formula` takes from outside itself, each with the bytes it stands at, or `None` where the text is not
/// one expression.
pub fn names_read(formula: &str) -> Option<Vec<(std::ops::Range<usize>, String)>> {
    let mut reader = Reader { text: formula, at: 0, names: Vec::new(), depth: 0 };
    reader.expression()?;
    reader.space()?;
    (reader.at == formula.len()).then_some(reader.names)
}

/// Brackets and `if`s within each other. A deeper formula is held as a text.
const DEEPEST: u32 = 200;

const WORDS: [&str; 21] = [
    "and", "as", "each", "else", "error", "false", "if", "in", "is", "let", "meta", "not", "null", "or", "otherwise",
    "section", "shared", "then", "true", "try", "type",
];
const HASH_WORDS: [&str; 11] = [
    "binary", "date", "datetime", "datetimezone", "duration", "infinity", "nan", "sections", "shared", "table", "time",
];
const KINDS: [&str; 18] = [
    "any", "anynonnull", "binary", "date", "datetime", "datetimezone", "duration", "function", "list", "logical", "none",
    "null", "number", "record", "table", "text", "time", "type",
];
/// The longer signs first.
const SIGNS: [&str; 12] = ["??", "<>", "<=", ">=", "=", "<", ">", "+", "-", "&", "*", "/"];

/// Whether `name` can stand in a formula without quotation marks.
pub fn is_plain(name: &str) -> bool {
    !WORDS.contains(&name) && name.starts_with(begins) && name.chars().all(goes_on)
}

fn begins(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn goes_on(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    names: Vec<(std::ops::Range<usize>, String)>,
    depth: u32,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    /// Goes past white space and comments; `None` where a comment does not end.
    fn space(&mut self) -> Option<()> {
        loop {
            let rest = self.rest();
            let trimmed = rest.trim_start();
            self.at += rest.len() - trimmed.len();
            if trimmed.starts_with("//") {
                self.at += trimmed.find(['\r', '\n']).unwrap_or(trimmed.len());
            } else if let Some(comment) = trimmed.strip_prefix("/*") {
                self.at += comment.find("*/")? + 4;
            } else {
                return Some(());
            }
        }
    }

    fn sign(&mut self, sign: &str) -> bool {
        let found = self.space().is_some() && self.rest().starts_with(sign);
        if found {
            self.at += sign.len();
        }
        found
    }

    /// The word at this place, without going past it.
    fn next_word(&mut self) -> &'a str {
        if self.space().is_none() || !self.rest().starts_with(begins) {
            return "";
        }
        let rest = self.rest();
        &rest[..rest.find(|c| !goes_on(c)).unwrap_or(rest.len())]
    }

    fn word(&mut self, word: &str) -> bool {
        let found = self.next_word() == word;
        if found {
            self.at += word.len();
        }
        found
    }

    /// A quoted text, whose first quotation mark stands here.
    fn quoted(&mut self) -> Option<String> {
        let from = self.at;
        self.at += 1;
        loop {
            self.at += self.rest().find('"')? + 1;
            if !self.rest().starts_with('"') {
                break;
            }
            self.at += 1;
        }
        let inside = &self.text[from + 1..self.at - 1];
        let mut parts = inside.split("#(");
        parts.next();
        for part in parts {
            let known = |name: &str| matches!(name, "cr" | "lf" | "tab" | "#")
                || matches!(name.len(), 4 | 8) && u32::from_str_radix(name, 16).is_ok_and(|number| char::from_u32(number).is_some());
            // `#(#)(` stands for `#(`: its own bracket has nothing after it to read.
            if !part.split_once(')')?.0.split(',').all(|name| known(name.trim())) {
                return None;
            }
        }
        super::unquoted(&self.text[from..self.at]).map(|(text, _)| text)
    }

    /// The name of a variable, parameter or query.
    fn name(&mut self) -> Option<String> {
        self.space()?;
        if self.rest().starts_with("#\"") {
            self.at += 1;
            return self.quoted();
        }
        let from = self.at;
        let word = self.next_word();
        if word.is_empty() || WORDS.contains(&word) {
            return None;
        }
        self.at += word.len();
        while let Some(more) = self.rest().strip_prefix('.').filter(|more| more.starts_with(begins)) {
            self.at += 1 + more.find(|c| !goes_on(c)).unwrap_or(more.len());
        }
        Some(self.text[from..self.at].to_owned())
    }

    /// The name of a field, which may be several words.
    fn field(&mut self) -> Option<String> {
        self.space()?;
        if self.rest().starts_with("#\"") {
            self.at += 1;
            return self.quoted();
        }
        let rest = self.rest();
        let name = rest[..rest.find(|c| !goes_on(c) && c != '.' && c != ' ')?].trim_end();
        self.at += name.len();
        (!name.is_empty()).then(|| name.to_owned())
    }

    /// The names read since `from` that are among `own` are not taken from outside.
    fn close(&mut self, from: usize, own: &[String]) {
        let inner = self.names.split_off(from);
        self.names.extend(inner.into_iter().filter(|(_, name)| !own.contains(name)));
    }

    fn expression(&mut self) -> Option<()> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let from = self.names.len();
        match self.next_word() {
            "each" => {
                self.at += 4;
                self.expression()?;
                self.close(from, &["_".to_owned()]);
            }
            "let" => {
                self.at += 3;
                let mut own = Vec::new();
                loop {
                    own.push(self.name()?);
                    self.sign("=").then_some(())?;
                    self.expression()?;
                    if !self.sign(",") {
                        break;
                    }
                }
                self.word("in").then_some(())?;
                self.expression()?;
                self.close(from, &own);
            }
            "if" => {
                self.at += 2;
                self.expression()?;
                self.word("then").then_some(())?;
                self.expression()?;
                self.word("else").then_some(())?;
                self.expression()?;
            }
            "error" => {
                self.at += 5;
                self.expression()?;
            }
            "try" => {
                self.at += 3;
                self.expression()?;
                if self.word("otherwise") {
                    self.expression()?;
                } else if self.word("catch") {
                    self.function()?.then_some(())?;
                }
            }
            _ => {
                if !self.function()? {
                    self.operands()?;
                }
            }
        }
        self.depth -= 1;
        Some(())
    }

    /// A function, if one stands here.
    fn function(&mut self) -> Option<bool> {
        self.space()?;
        let (at, from) = (self.at, self.names.len());
        let own = self.parameters(false).filter(|_| {
            (!self.word("as") || self.kind().is_some()) && self.sign("=>")
        });
        let Some(own) = own else {
            self.at = at;
            self.names.truncate(from);
            return Some(false);
        };
        self.expression()?;
        self.close(from, &own);
        Some(true)
    }

    /// The parameters of a function between their brackets; those of a function's type all have a type.
    fn parameters(&mut self, typed: bool) -> Option<Vec<String>> {
        self.sign("(").then_some(())?;
        let mut own = Vec::new();
        if self.sign(")") {
            return Some(own);
        }
        loop {
            // A parameter may itself be named `optional`.
            let at = self.at;
            if self.word("optional") && !begins(self.next_word().chars().next().unwrap_or('.')) && !self.rest().starts_with("#\"") {
                self.at = at;
            }
            own.push(self.name()?);
            if self.word("as") {
                if typed { self.type_of()? } else { self.kind()? }
            } else if typed {
                return None;
            }
            if self.sign(")") {
                return Some(own);
            }
            self.sign(",").then_some(())?;
        }
    }

    /// `text`, `nullable number` and the like.
    fn kind(&mut self) -> Option<()> {
        self.word("nullable");
        let word = self.next_word();
        KINDS.contains(&word).then(|| self.at += word.len())
    }

    /// Operands with the signs between them. Which of them belong together does not matter here.
    fn operands(&mut self) -> Option<()> {
        loop {
            self.operand()?;
            loop {
                let word = self.next_word();
                match word {
                    "is" | "as" => {
                        self.at += 2;
                        self.kind()?;
                    }
                    "and" | "or" | "meta" => {
                        self.at += word.len();
                        break;
                    }
                    _ => {
                        let rest = self.rest();
                        let Some(sign) = SIGNS.iter().find(|sign| rest.starts_with(**sign)).filter(|_| !rest.starts_with("=>")) else {
                            return Some(());
                        };
                        self.at += sign.len();
                        break;
                    }
                }
            }
        }
    }

    fn operand(&mut self) -> Option<()> {
        while self.sign("+") || self.sign("-") || self.word("not") {}
        if self.word("type") {
            return self.type_of();
        }
        self.primary()
    }

    fn type_of(&mut self) -> Option<()> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let at = self.at;
        if self.word("nullable") {
            self.type_of()?;
        } else if self.word("table") {
            self.space()?;
            if self.rest().starts_with('[') {
                self.fields()?;
            } else if self.rest().starts_with('(') || self.rest().starts_with("#\"") || !matches!(self.next_word(), "" | "and" | "as" | "else" | "in" | "is" | "meta" | "or" | "otherwise" | "then" | "catch") {
                self.primary()?;
            }
        } else if self.word("function") {
            self.space()?;
            if self.rest().starts_with('(') {
                self.parameters(true)?;
                self.word("as").then_some(())?;
                self.type_of()?;
            }
        } else if self.sign("{") {
            self.type_of()?;
            self.sign("}").then_some(())?;
        } else if self.sign("[") {
            self.at -= 1;
            self.fields()?;
        } else {
            let word = self.next_word();
            if KINDS.contains(&word) && !self.rest()[word.len()..].starts_with('.') {
                self.at += word.len();
            } else {
                self.at = at;
                self.primary()?;
            }
        }
        self.depth -= 1;
        Some(())
    }

    /// The fields of a record's or table's type.
    fn fields(&mut self) -> Option<()> {
        self.sign("[").then_some(())?;
        if self.sign("]") {
            return Some(());
        }
        loop {
            if self.sign("...") {
                return self.sign("]").then_some(());
            }
            // `field` takes `optional Name` for one name of two words, which is as well.
            self.field()?;
            if self.sign("=") {
                self.type_of()?;
            }
            if self.sign("]") {
                return Some(());
            }
            self.sign(",").then_some(())?;
        }
    }

    fn primary(&mut self) -> Option<()> {
        self.space()?;
        let rest = self.rest();
        let first = rest.chars().next()?;
        let number = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
        if first == '"' {
            self.quoted()?;
        } else if rest.starts_with("#!\"") {
            self.at += 2;
            self.quoted()?;
        } else if rest.starts_with("...") {
            self.at += 3;
        } else if number(rest) || first == '.' && number(&rest[1..]) {
            self.number()?;
        } else if first == '(' {
            self.at += 1;
            self.expression()?;
            self.sign(")").then_some(())?;
        } else if first == '{' {
            self.at += 1;
            if !self.sign("}") {
                loop {
                    self.expression()?;
                    if self.sign("..") {
                        self.expression()?;
                    }
                    if self.sign("}") {
                        break;
                    }
                    self.sign(",").then_some(())?;
                }
            }
        } else if first == '[' {
            self.record_or_field()?;
        } else if first == '#' && !rest.starts_with("#\"") {
            let word = &rest[1..rest[1..].find(|c| !goes_on(c)).map_or(rest.len(), |end| end + 1)];
            HASH_WORDS.contains(&word).then_some(())?;
            self.at += 1 + word.len();
        } else if matches!(self.next_word(), "true" | "false" | "null") {
            self.at += self.next_word().len();
        } else {
            self.sign("@");
            self.space()?;
            let mut from = self.at;
            let mut name = self.name()?;
            if self.rest().starts_with('!') {
                self.at += 1;
                if name != "Section1" {
                    self.name()?;
                    return self.after();
                }
                from = self.at;
                name = self.name()?;
            }
            self.names.push((from..self.at, name));
        }
        self.after()
    }

    fn number(&mut self) -> Option<()> {
        let digits = |text: &str| text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
        let rest = self.rest();
        if let Some(hex) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
            let count = hex.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(hex.len());
            self.at += 2 + count;
            (count > 0).then_some(())?;
        } else {
            self.at += digits(rest);
            if let Some(more) = self.rest().strip_prefix('.').filter(|more| digits(more) > 0) {
                self.at += 1 + digits(more);
            }
            if let Some(power) = self.rest().strip_prefix(['e', 'E']) {
                let sign = usize::from(power.starts_with(['+', '-']));
                let count = digits(&power[sign..]);
                (count > 0).then_some(())?;
                self.at += 1 + sign + count;
            }
        }
        (!self.rest().starts_with(goes_on)).then_some(())
    }

    /// `[]`, `[A = 1]`, `[A]` or `[[A], [B]]`.
    fn record_or_field(&mut self) -> Option<()> {
        self.sign("[").then_some(())?;
        self.space()?;
        if self.sign("]") {
            return Some(());
        }
        if self.rest().starts_with('[') {
            return self.several_fields();
        }
        let from = self.names.len();
        let mut own = vec![self.field()?];
        if self.sign("]") {
            self.sign_once('?');
            return Some(());
        }
        loop {
            self.sign("=").then_some(())?;
            self.expression()?;
            if self.sign("]") {
                self.close(from, &own);
                return Some(());
            }
            self.sign(",").then_some(())?;
            own.push(self.field()?);
        }
    }

    /// `[A], [B]]` of several fields taken at once.
    fn several_fields(&mut self) -> Option<()> {
        loop {
            self.sign("[").then_some(())?;
            self.field()?;
            self.sign("]").then_some(())?;
            if self.sign("]") {
                self.sign_once('?');
                return Some(());
            }
            self.sign(",").then_some(())?;
        }
    }

    /// Calls, items and fields after a value.
    fn after(&mut self) -> Option<()> {
        loop {
            self.space()?;
            if self.sign("(") {
                if !self.sign(")") {
                    loop {
                        self.expression()?;
                        if self.sign(")") {
                            break;
                        }
                        self.sign(",").then_some(())?;
                    }
                }
            } else if self.sign("{") {
                self.expression()?;
                self.sign("}").then_some(())?;
                self.sign_once('?');
            } else if self.sign("[") {
                self.space()?;
                if self.rest().starts_with('[') {
                    self.several_fields()?;
                } else {
                    self.field()?;
                    self.sign("]").then_some(())?;
                    self.sign_once('?');
                }
            } else {
                return Some(());
            }
        }
    }

    /// One sign that is not the first of two.
    fn sign_once(&mut self, sign: char) {
        if self.space().is_some() && self.rest().strip_prefix(sign).is_some_and(|rest| !rest.starts_with(sign)) {
            self.at += sign.len_utf8();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_as_people_write_them() {
        for formula in [
            "1", "-1.5e+3", ".5", "0xFF", "\"a;\"\"b\"", "null", "...", "{}", "{1..5, 7}", "{\"a\"..\"z\"}{0}", "[]", "[A = 1, B b.c = [A]]",
            "let\r\n    Source = \"a;b\" // said; so\r\nin\r\n    Source",
            "let Source = Csv.Document(File.Contents(\"C:\\a.csv\"),[Delimiter=\",\", Columns=3, Encoding=1252, QuoteStyle=QuoteStyle.None]), #\"Changed Type\" = Table.TransformColumnTypes(Source,{{\"Date\", type date}, {\"n\", Int64.Type}}), #\"Filtered Rows\" = Table.SelectRows(#\"Changed Type\", each ([n] <> null and [n] > 3) or not List.Contains({1, 2}, [n])) in #\"Filtered Rows\"",
            "(a, optional b as nullable number) as table => if b = null then a else a & #table({\"x\"}, {{b}})",
            "() => #date(2025, 1, 2)", "Excel.CurrentWorkbook(){[Name=\"Table1\"]}[Content]", "a{[Name=\"x\"]}?[Content]?", "a?? b", "a{0} ?? 1", "[A] ?? [B]?",
            "try Number.From(x) otherwise null", "try x catch (e) => e[Message]", "error [Reason = \"r\", Message = \"m\"]",
            "type table [Name = text, #\"Order Id\" = Int64.Type, optional Other = nullable number, ...]", "#table(type table [A=text], {})",
            "Value.ReplaceType(x, type function (a as text, optional b as {number}) as any)", "x is nullable text and y as number > 3",
            "Table.SelectColumns(t, {\"a\"})[[a], [b]]?", "each _ * 2", "(x) => (y) => x + y", "((1 + 2)) * 3", "@Fact(n - 1)", "Section1!Other", "1 meta [Documentation.Name = \"n\"]", "type table", "type {[A = text]}", "#shared", "#!\"(2\"", "\"#(cr,lf)#(#)(x) #(00e9)\"", "/* a */ 1 /* ; */", "(optional) => optional",
            "Json.Document(Web.Contents(\"https://example.com/\" & id, [Headers = [#\"Content-Type\" = \"application/json\"]]))",
        ] {
            assert!(names_read(formula).is_some(), "{formula}");
        }
        for formula in ["", "(2", "let in", "this is not a formula", "1; shared Other = 2", "let a = 1, in a", "1 +", "\"a", "\"#(what)\"", "[A = 1", "/* a", "if a then b", "#name", "1a", "a b", "(5", "x is text1", "=1", "each"] {
            assert_eq!(names_read(formula), None, "{formula}");
        }
        assert_eq!(names_read(&"(".repeat(100_000)), None);
    }

    #[test]
    fn names_from_outside() {
        let names = |formula: &str| names_read(formula).unwrap().into_iter().map(|(_, name)| name).collect::<Vec<_>>();
        assert_eq!(names("let a = b, c = a in c & d"), ["b", "d"]);
        assert_eq!(names("[a = b, b = a, c = e[a]]"), ["e"]);
        assert_eq!(names("each [Plain] + _ + Plain"), ["Plain"]);
        assert_eq!(names("(x) => x + #\"Two words\" + Section1!Plain + Table.From(x)"), ["Two words", "Plain", "Table.From"]);
        assert_eq!(names("(x + y)"), ["x", "y"]);
        let read = names_read("1 + #\"A b\"").unwrap();
        assert_eq!(read[0].0, 4..10);
    }
}
