//! The code of a VBA module as the Visual Basic editor counts its lines and finds its procedures (dc-oxh8w.41). A
//! procedure's lines start after the one before it, so the comments above it are its own; those after the last one belong to
//! that. Everything here is what Excel 16.0.20729 answered (tests/fixtures/format-answers/macro-code.tsv).

/// `vbext_ProcKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProcKind {
    Proc = 0,
    Let = 1,
    Set = 2,
    Get = 3,
}

/// A procedure: its lines from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Procedure {
    pub name: String,
    pub kind: ProcKind,
    /// The first of its lines.
    pub start: usize,
    /// The one with `Sub`, `Function` or `Property`.
    pub body: usize,
    /// The last of them.
    pub end: usize,
}

/// Where `Find` found its text: line and column from 1, the end column behind the last letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

/// How `Find` compares.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Sought {
    pub whole_word: bool,
    pub match_case: bool,
    pub pattern: bool,
}

/// The lines of a module's code.
pub(crate) fn lines(code: &str) -> Vec<&str> {
    code.lines().collect()
}

fn letter(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The words of a line before a comment or a text.
fn words(line: &str) -> impl Iterator<Item = &str> {
    let end = line.find(['\'', '"']).unwrap_or(line.len());
    line[..end].split(|c: char| !letter(c)).filter(|word| !word.is_empty())
}

/// What a line declares: the procedure's name and kind.
fn declared(line: &str) -> Option<(&str, ProcKind)> {
    let mut words = words(line);
    let mut word = words.next()?;
    while ["public", "private", "friend", "static"].iter().any(|own| word.eq_ignore_ascii_case(own)) {
        word = words.next()?;
    }
    let is = |own: &str| word.eq_ignore_ascii_case(own);
    if is("Sub") || is("Function") {
        return Some((words.next()?, ProcKind::Proc));
    }
    if !is("Property") {
        return None;
    }
    let kind = match words.next()? {
        how if how.eq_ignore_ascii_case("Get") => ProcKind::Get,
        how if how.eq_ignore_ascii_case("Let") => ProcKind::Let,
        how if how.eq_ignore_ascii_case("Set") => ProcKind::Set,
        _ => return None,
    };
    Some((words.next()?, kind))
}

fn ends(line: &str) -> bool {
    let mut words = words(line);
    words.next().is_some_and(|word| word.eq_ignore_ascii_case("End"))
        && words.next().is_some_and(|word| ["Sub", "Function", "Property"].iter().any(|own| word.eq_ignore_ascii_case(own)))
}

/// Whether nothing is declared on a line.
fn idle(line: &str) -> bool {
    let line = line.trim_start();
    line.is_empty() || line.starts_with('\'') || words(line).next().is_some_and(|word| word.eq_ignore_ascii_case("Rem"))
}

/// How many lines stand before the first procedure's own.
pub(crate) fn declarations(lines: &[&str]) -> usize {
    match lines.iter().position(|line| declared(line).is_some()) {
        None => lines.len(),
        Some(first) => lines[..first].iter().rposition(|line| !idle(line)).map_or(0, |last| last + 1),
    }
}

/// The procedures of a module in their order.
pub(crate) fn procedures(lines: &[&str]) -> Vec<Procedure> {
    let mut found: Vec<Procedure> = Vec::new();
    let mut start = declarations(lines) + 1;
    let mut open = false;
    for (index, line) in lines.iter().enumerate() {
        if open {
            if ends(line) {
                open = false;
                if let Some(own) = found.last_mut() {
                    own.end = index + 1;
                }
                start = index + 2;
            }
        } else if let Some((name, kind)) = declared(line) {
            found.push(Procedure { name: name.to_owned(), kind, start, body: index + 1, end: lines.len() });
            // A procedure can stand on one line.
            match line.rsplit(':').next().is_some_and(ends) {
                true => {
                    found.last_mut().expect("just pushed").end = index + 1;
                    start = index + 2;
                }
                false => open = true,
            }
        }
    }
    if let Some(last) = found.last_mut() {
        last.end = lines.len();
    }
    found
}

/// The procedure that a line belongs to.
pub(crate) fn procedure_at<'a>(found: &'a [Procedure], line: usize) -> Option<&'a Procedure> {
    found.iter().find(|own| (own.start..=own.end).contains(&line))
}

/// How many letters of `text` a pattern takes from its start: `*` for any letters, `?` for one, `#` for a digit, and
/// `[...]` for one of a list. The fewest that fit.
fn taken(pattern: &[char], text: &[char], same: &dyn Fn(char, char) -> bool) -> Option<usize> {
    let Some((first, rest)) = pattern.split_first() else { return Some(0) };
    let one = |rest: &[char], fits: bool| fits.then(|| taken(rest, &text[1..], same)).flatten().map(|more| more + 1);
    match first {
        '*' => (0..=text.len()).find_map(|skipped| taken(rest, &text[skipped..], same).map(|more| skipped + more)),
        '?' => one(rest, !text.is_empty()),
        '#' => one(rest, text.first().is_some_and(char::is_ascii_digit)),
        '[' if rest.contains(&']') => {
            let end = rest.iter().position(|c| *c == ']')?;
            let (not, list) = match &rest[..end] {
                ['!', list @ ..] => (true, list),
                list => (false, list),
            };
            let own = *text.first()?;
            let mut within = false;
            let mut at = 0;
            while at < list.len() {
                if at + 2 < list.len() && list[at + 1] == '-' {
                    within |= (list[at]..=list[at + 2]).contains(&own);
                    at += 3;
                } else {
                    within |= same(list[at], own);
                    at += 1;
                }
            }
            one(&rest[end + 1..], within != not)
        }
        letter => one(rest, text.first().is_some_and(|own| same(*letter, *own))),
    }
}

/// Looks for `target` between two places. An end of -1 is the module's; a start behind the module is its beginning.
pub(crate) fn find(lines: &[&str], target: &str, from: (i32, i32), to: (i32, i32), how: Sought) -> Option<Place> {
    let count = lines.len() as i32;
    let (from, to) = if from.0 > count { ((1, 1), (-1, -1)) } else { (from, to) };
    let last = if to.0 < 0 { count } else { to.0.min(count) };
    let target: Vec<char> = target.chars().collect();
    if target.is_empty() {
        return None;
    }
    let same = |one: char, other: char| one == other || !how.match_case && one.to_lowercase().eq(other.to_lowercase());
    for number in from.0.max(1)..=last {
        let text: Vec<char> = lines[number as usize - 1].chars().collect();
        let start = if number == from.0 { (from.1.max(1) - 1) as usize } else { 0 };
        let end = if number == to.0 && to.1 > 0 { (to.1 as usize - 1).min(text.len()) } else { text.len() };
        for at in start..end {
            let size = if how.pattern {
                taken(&target, &text[at..end], &same)
            } else {
                (at + target.len() <= end && target.iter().zip(&text[at..]).all(|(one, other)| same(*one, *other))).then_some(target.len())
            };
            let Some(size) = size.filter(|size| *size > 0) else { continue };
            let whole = (at == 0 || !letter(text[at - 1])) && text.get(at + size).is_none_or(|next| !letter(*next));
            if !how.whole_word || whole {
                return Some(Place { line: number as usize, column: at + 1, end_line: number as usize, end_column: at + size + 1 });
            }
        }
    }
    None
}

/// The words of the language with the letters the editor gives them. Those with a `(` behind them are functions, whose
/// arguments follow without a space.
const WORDS: &str = "AddressOf Alias And Any As Boolean ByRef Byte ByVal Call Case Close Const Currency Date Debug Declare Dim Do \
    Double Each Else ElseIf Empty End EndIf Enum Eqv Erase Error Event Exit Explicit False For Friend Function Get Global GoSub GoTo \
    If Imp Implements In Input Integer Is Let Lib Like Line Lock Long LongLong LongPtr Loop LSet Me Mod Name New Next Not Nothing \
    Null Object On Open Option Optional Or ParamArray Preserve Print Private Property PtrSafe Public Put RaiseEvent Random ReDim \
    Rem Resume Return RSet Seek Select Set Single Static Step Stop String Sub Then To True Type TypeOf Unlock Until Variant Wend \
    While With WithEvents Write Xor Abs( Array( Asc( CBool( CByte( CCur( CDate( CDbl( CDec( Chr( CInt( CLng( CreateObject( CStr( CVar( \
    Date( DateAdd( DateDiff( DateSerial( Dir( Fix( Format( InputBox( InStr( InStrRev( Int( IsArray( IsDate( IsEmpty( IsError( IsNull( \
    IsNumeric( IsObject( Join( LBound( LCase( Left( Len( LTrim( Mid( MsgBox( Now( Replace( Right( Rnd( Round( RTrim( Sgn( Space( Split( \
    Sqr( StrComp( StrConv( Timer( Trim( TypeName( UBound( UCase( Val( WorksheetFunction( Cells( Range( Rows( Columns( Worksheets( Sheets(";

/// A piece of a line of code.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Piece {
    /// A word of the language, a name, and what stands for a value.
    Word,
    Name,
    Value,
    /// An operator between two values, one before a value, and `:=`.
    Between,
    Before,
    Named,
    Open,
    Close,
    Comma,
    Colon,
    /// `.` and `!`, with nothing beside them.
    Joint,
    Comment,
}

/// Gives code that a macro enters the spaces and the words that the editor gives it: `x=1` is `x = 1`. Names keep the letters they
/// have, where the editor gives them those of their declaration. A line that is a comment or an instruction to the
/// compiler stays as it is.
pub(crate) fn tidy(lines: &mut [String]) {
    let mut held = false;
    // The line before goes on after a value.
    let mut value = false;
    for line in lines {
        // What follows a comment that goes on is comment too.
        let comment = held;
        let (text, in_comment) = if comment { (line.clone(), true) } else { tidied(line, value) };
        held = in_comment && line.ends_with(" _");
        value = line.strip_suffix(" _").is_some_and(|text| text.ends_with(|c: char| c.is_alphanumeric() || ")]\"".contains(c)));
        *line = text;
    }
}

/// The word of the language that `word` is.
fn known(word: &str, call: bool) -> Option<&'static str> {
    WORDS.split_ascii_whitespace().find_map(|own| match own.strip_suffix('(') {
        Some(function) => (call && function.eq_ignore_ascii_case(word)).then_some(function),
        None => own.eq_ignore_ascii_case(word).then_some(own),
    })
}

fn tidied(line: &str, value: bool) -> (String, bool) {
    let body = line.trim_start();
    let margin = &line[..line.len() - body.len()];
    if body.is_empty() || body.starts_with(['\'', '#']) || body.get(..4).is_some_and(|word| word.eq_ignore_ascii_case("rem ")) {
        return (line.to_owned(), body.starts_with(['\'']) || !body.starts_with('#') && !body.is_empty());
    }
    let letters: Vec<char> = body.chars().collect();
    let mut out = String::from(margin);
    let mut before: Option<(Piece, String)> = None;
    let mut declares = false;
    let mut at = 0;
    while at < letters.len() {
        let start = at;
        while at < letters.len() && letters[at].is_whitespace() {
            at += 1;
        }
        let gap: String = letters[start..at].iter().collect();
        let Some(&first) = letters.get(at) else { break };
        let from = at;
        let next = |at: usize| letters.get(at).copied().unwrap_or('\0');
        // Whether a value ends here, so that an operator stands between two.
        let after_value = value && before.is_none() || matches!(before, Some((Piece::Name | Piece::Value | Piece::Close, _)))
            || matches!(&before, Some((Piece::Word, word)) if ["True", "False", "Nothing", "Empty", "Null", "Me", "Date", "Now"].contains(&word.as_str()));
        let mut piece = Piece::Value;
        if first == '\'' {
            at = letters.len();
            piece = Piece::Comment;
        } else if first == '"' {
            at += 1;
            while at < letters.len() {
                at += 1;
                if letters[at - 1] == '"' {
                    if next(at) != '"' {
                        break;
                    }
                    at += 1;
                }
            }
        } else if first == '[' {
            while at < letters.len() && letters[at] != ']' {
                at += 1;
            }
            at = (at + 1).min(letters.len());
            piece = Piece::Name;
        } else if first == '_' && at + 1 == letters.len() {
            // The line goes on.
            at += 1;
            piece = Piece::Comment;
        } else if first == '#' {
            // A date, or the number of a file.
            let end = (at + 1..letters.len()).find(|&end| letters[end] == '#').filter(|&end| {
                letters[at + 1..end].iter().all(|c| c.is_alphanumeric() || " /:-,.".contains(*c)) && letters[at + 1..end].iter().any(|c| "/:-".contains(*c))
            });
            at = end.map_or(at + 1, |end| end + 1);
            piece = if end.is_some() { Piece::Value } else { Piece::Before };
        } else if first.is_ascii_digit() || first == '.' && next(at + 1).is_ascii_digit() && !after_value || first == '&' && "HhOo".contains(next(at + 1)) && !after_value {
            if first == '&' {
                at += 2;
                while next(at).is_ascii_hexdigit() {
                    at += 1;
                }
            } else {
                while next(at).is_ascii_digit() || next(at) == '.' {
                    at += 1;
                }
                if "eEdD".contains(next(at)) && (next(at + 1).is_ascii_digit() || "+-".contains(next(at + 1)) && next(at + 2).is_ascii_digit()) {
                    at += 2;
                    while next(at).is_ascii_digit() {
                        at += 1;
                    }
                }
            }
            if "%&!#@^".contains(next(at)) && next(at) != '\0' {
                at += 1;
            }
        } else if letter(first) {
            while letter(next(at)) {
                at += 1;
            }
            piece = Piece::Name;
            if "%&!#@$".contains(next(at)) && next(at) != '\0' && !letter(next(at + 1)) {
                at += 1;
            }
        } else {
            at += 1;
            piece = match first {
                '(' => Piece::Open,
                ')' => Piece::Close,
                ',' | ';' => Piece::Comma,
                '.' | '!' => Piece::Joint,
                ':' if next(at) == '=' => {
                    at += 1;
                    Piece::Named
                }
                ':' => Piece::Colon,
                '-' | '+' if !after_value => Piece::Before,
                _ => {
                    if "<>".contains(first) && "<>=".contains(next(at)) && next(at) != first && next(at) != '\0' {
                        at += 1;
                    }
                    Piece::Between
                }
            };
        }
        let mut word: String = letters[from..at].iter().collect();
        let follows = |c: char| letters[at..].iter().find(|c| !c.is_whitespace()) == Some(&c);
        let named_argument = follows(':') && letters[at..].iter().collect::<String>().trim_start().starts_with(":=");
        if piece == Piece::Name && !matches!(before, Some((Piece::Joint, _))) && !named_argument
            && let Some(own) = known(&word, follows('(') || before.is_none() || matches!(before, Some((Piece::Word, _))))
        {
            // A function's name is a name.
            let language = WORDS.split_ascii_whitespace().any(|listed| listed == own);
            word = own.to_owned();
            piece = if language { Piece::Word } else { Piece::Name };
            declares |= ["Dim", "Const", "Static", "ReDim", "Declare"].contains(&own);
        }
        let space = match (&before, piece) {
            (None, _) | (Some((Piece::Open | Piece::Joint | Piece::Before | Piece::Named, _)), _) => "",
            (_, Piece::Close | Piece::Comma | Piece::Colon | Piece::Named) => "",
            (_, Piece::Comment) => if gap.is_empty() { " " } else { gap.as_str() },
            // `Dim x   As Long` keeps its columns, and `Print (x)` its space.
            (_, Piece::Word) if declares && word == "As" && gap.len() > 1 => gap.as_str(),
            (Some((Piece::Name | Piece::Close | Piece::Value, _)), Piece::Open | Piece::Joint) => if gap.is_empty() { "" } else { " " },
            (Some((Piece::Word, own)), Piece::Open) if ["Array", "Date", "String", "Error", "Input", "Variant", "Me", "Get"].contains(&own.as_str()) => {
                if gap.is_empty() { "" } else { " " }
            }
            (Some((Piece::Word, own)), Piece::Joint) if own == "Me" || own == "Debug" => "",
            // A letter behind a value, such as the `&` of `a& `, was never apart.
            (Some((Piece::Name | Piece::Value, _)), Piece::Name | Piece::Value) if gap.is_empty() && first != '"' => "",
            _ => " ",
        };
        out.push_str(space);
        out.push_str(&word);
        before = Some((piece, word));
        if piece == Piece::Comment {
            let comment = first == '\'';
            return (out, comment);
        }
    }
    (out, false)
}

/// Text of a file that is not UTF-8: the Windows code page of Western Europe.
pub(crate) fn western(bytes: &[u8]) -> String {
    calc_func::windows_1252_text(bytes)
}

/// A name that a module, a class or a project can have.
pub(crate) fn valid_name(name: &str) -> bool {
    const RESERVED: &str = "AddressOf Alias And Any As Boolean ByRef Byte ByVal Call Case CBool CByte CCur CDate CDbl CDec CInt CLng \
        CLngLng CLngPtr Close Const CSng CStr Currency CVar CVErr Date Debug Declare DefBool DefByte DefCur DefDate DefDbl DefInt \
        DefLng DefObj DefSng DefStr DefVar Dim Do Double Each Else ElseIf Empty End EndIf Enum Eqv Erase Error Event Exit False Fix \
        For Friend Function Get Global GoSub GoTo If Imp Implements In Input Int Integer Is LBound Len LenB Let Like Local Lock Long \
        LongLong LongPtr Loop LSet Me Mod New Next Not Nothing Null On Open Option Optional Or ParamArray Preserve Print Private \
        Property PSet Public Put RaiseEvent ReDim Rem Resume Return RSet Seek Select Set Sgn Shared Single Spc Static Stop String Sub \
        Tab Then To True Type TypeOf UBound Unlock Until Variant Wend While With WithEvents Write Xor";
    name.chars().next().is_some_and(char::is_alphabetic) && name.chars().all(letter) && name.encode_utf16().count() <= 31
        && !RESERVED.split_ascii_whitespace().any(|own| own.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "End Sub\nOption Explicit\nPrivate n As Long\n\n' about First\nSub First()\n n = 1\nEnd Sub\n\n' about Second\n\
        Public Function Second(ByVal a As Long) As Long\n Second = a\nEnd Function\nProperty Get Prop() As Long\n Prop = n\n\
        End Property\nProperty Let Prop(ByVal v As Long)\n n = v\nEnd Property\n' at the end\nSub First()\nx = 1\nEnd Sub\n' far";

    #[test]
    fn procedures_have_the_lines_excel_gives_them() {
        let lines = lines(CODE);
        assert_eq!((lines.len(), declarations(&lines)), (24, 3));
        let all: Vec<_> = procedures(&lines).into_iter().map(|own| (own.name, own.kind as i32, own.start, own.body, own.end)).collect();
        assert_eq!(all, [
            ("First".to_owned(), 0, 4, 6, 8), ("Second".to_owned(), 0, 9, 11, 13), ("Prop".to_owned(), 3, 14, 14, 16),
            ("Prop".to_owned(), 1, 17, 17, 19), ("First".to_owned(), 0, 20, 21, 24),
        ]);
    }

    #[test]
    fn text_is_found_where_excel_finds_it() {
        let lines = lines(CODE);
        let at = |target: &str, from, to, whole_word, match_case, pattern| {
            find(&lines, target, from, to, Sought { whole_word, match_case, pattern }).map(|p| (p.line, p.column, p.end_line, p.end_column))
        };
        assert_eq!(at("second", (1, 1), (-1, -1), false, false, false), Some((10, 9, 10, 15)));
        assert_eq!(at("second", (1, 1), (-1, -1), false, true, false), None);
        assert_eq!(at("Sec", (1, 1), (-1, -1), true, false, false), None);
        assert_eq!(at("Sec*a", (1, 1), (-1, -1), false, false, true), Some((11, 17, 11, 28)));
        assert_eq!(at("End", (8, 1), (12, 5), false, false, false), Some((8, 1, 8, 4)));
        assert_eq!(at("n", (6, 1), (6, 2), true, false, false), None);
        assert_eq!(at("n", (99, 1), (100, 2), true, false, false), Some((3, 9, 3, 10)));
    }

    #[test]
    fn entered_code_looks_as_the_editor_writes_it() {
        for (given, own) in [
            ("x=1", "x = 1"),
            ("dim q as long", "Dim q As Long"),
            ("sub second(BYVAL a as INTEGER)", "Sub second(ByVal a As Integer)"),
            ("  if a>1 then msgbox\"hi\"", "  If a > 1 Then MsgBox \"hi\""),
            ("end sub", "End Sub"),
            ("for i=1TO 3:  cells( i,1 ).value=i :next", "For i = 1 To 3: Cells(i, 1).value = i: Next"),
            ("PUBLIC CONST abc$=\"x\"", "Public Const abc$ = \"x\""),
            ("    a = b _", "    a = b _"),
            ("  + c", "  +c"),
            ("' x=1", "' x=1"),
            ("Dim x      As Long   ' note", "Dim x      As Long   ' note"),
            ("y=-1:z=a-1", "y = -1: z = a - 1"),
            ("Call Go(Type:=1,Name:=\"b\"\"c\")", "Call Go(Type:=1, Name:=\"b\"\"c\")"),
            ("Sheets(1).Range(\"A1\").Value=#1/2/2020#", "Sheets(1).Range(\"A1\").Value = #1/2/2020#"),
            ("Open f For Output As #1", "Open f For Output As #1"),
            ("Print #1,x &\"a\"", "Print #1, x & \"a\""),
            ("If(a)Then b=1E-5", "If (a) Then b = 1E-5"),
            ("Private Sub Worksheet_Change(ByVal Target As Range)", "Private Sub Worksheet_Change(ByVal Target As Range)"),
            ("#If VBA7 Then", "#If VBA7 Then"),
            ("Me.Name=[A1]&&HFF", "Me.Name = [A1] & &HFF"),
        ] {
            let mut lines = [given.to_owned()];
            tidy(&mut lines);
            assert_eq!(lines[0], own, "{given}");
        }
        // The sign that begins a line stands between two values only where the line before goes on after one.
        let mut lines = ["a=b _".to_owned(), "  +c".to_owned()];
        tidy(&mut lines);
        assert_eq!(lines, ["a = b _", "  + c"]);
    }

    #[test]
    fn names_of_modules() {
        assert!(valid_name("Work") && valid_name("Ünit_1"));
        assert!(!valid_name("1a") && !valid_name("a b") && !valid_name("Sub") && !valid_name(""));
    }
}
