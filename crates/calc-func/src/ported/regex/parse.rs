//! The pattern parser: PCRE2's pattern syntax (pcre2pattern, pcre2syntax) read into a tree, with
//! UTF and UCP set as Excel sets them. A pattern PCRE2 does not compile is [`Invalid`].

use super::PatternError::{self, Invalid};
use super::class::{AsciiClass, Caseless, Class, Item, Set, SetOp};
use super::unicode;

type Parse<T> = Result<T, PatternError>;

/// The newline convention: which characters `.`, `$`, `^` in multiline mode and the `#` comments of
/// extended mode treat as line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Newline {
    Cr,
    Lf,
    CrLf,
    Any,
    AnyCrLf,
    Nul,
}

impl Newline {
    /// Whether a CR LF is one newline.
    pub(super) fn takes_cr_lf(self) -> bool {
        matches!(self, Newline::AnyCrLf | Newline::CrLf | Newline::Any)
    }

    /// The length of the newline that starts at `at`, if one does.
    pub(super) fn at(self, text: &[char], at: usize) -> Option<usize> {
        let ch = *text.get(at)?;
        let crlf = ch == '\r' && text.get(at + 1) == Some(&'\n');
        match self {
            Newline::Cr => (ch == '\r').then_some(1),
            Newline::Lf => (ch == '\n').then_some(1),
            Newline::CrLf => crlf.then_some(2),
            Newline::AnyCrLf => match ch {
                '\r' => Some(if crlf { 2 } else { 1 }),
                '\n' => Some(1),
                _ => None,
            },
            Newline::Any => match ch {
                '\r' => Some(if crlf { 2 } else { 1 }),
                '\n' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => Some(1),
                _ => None,
            },
            Newline::Nul => (ch == '\0').then_some(1),
        }
    }

    /// Whether a newline ends just before `at`.
    pub(super) fn before(self, text: &[char], at: usize) -> bool {
        if at == 0 {
            return false;
        }
        let ch = text[at - 1];
        match self {
            Newline::Cr => ch == '\r',
            Newline::Lf => ch == '\n',
            Newline::CrLf => ch == '\n' && at >= 2 && text[at - 2] == '\r',
            Newline::AnyCrLf => matches!(ch, '\r' | '\n'),
            Newline::Any => matches!(ch, '\r' | '\n' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'),
            Newline::Nul => ch == '\0',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Assertion {
    /// `\A`, and `^` outside multiline mode.
    Start,
    /// `^` in multiline mode: the start, or after any newline, the last too (Excel:
    /// REGEXEXTRACT("a"&CHAR(10),"(?m)^",1) finds two empty matches).
    StartLine,
    /// `\z`.
    End,
    /// `\Z`, and `$` outside multiline mode: the end, or before a newline that ends the text.
    EndOrFinalNewline,
    /// `$` in multiline mode: the end, or before any newline.
    EndLine,
    WordBoundary { ascii: bool },
    NotWordBoundary { ascii: bool },
    /// `\G`: where this search began.
    SearchStart,
    /// `[[:<:]]` and `[[:>:]]`, which read word characters as `\w` does.
    WordStart { ascii: bool },
    WordEnd { ascii: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Verb {
    /// Groups to close (the capturing groups around it, innermost first).
    Accept(Vec<usize>),
    Fail,
    Commit,
    Prune,
    Skip,
    SkipTo(String),
    Then,
    Mark(String),
}

/// A group named in a reference, before or after names are resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Number(usize),
    Name(String),
    /// Resolved: the groups (several for a duplicated name), in pattern order.
    Groups(Vec<usize>),
}

impl Target {
    pub(super) fn groups(&self) -> &[usize] {
        match self {
            Target::Groups(groups) => groups,
            _ => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Cond {
    Group(Target),
    Recursion(Option<Target>),
    Define,
    /// `(?(VERSION>=n.m)...)`, decided when the pattern is read.
    Version(bool),
    Assert { behind: bool, negate: bool, body: Box<Node> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Node {
    Empty,
    Char { ch: char, caseless: Caseless },
    Set(Box<Set>),
    /// `.` with dotall, and `\C`.
    AnyChar,
    /// `.` without dotall, and `\N`.
    NotNewline,
    /// `\R`, with `\R` matching only CR, LF or CR LF when `anycrlf`.
    Linebreak { anycrlf: bool },
    /// `\X`.
    Grapheme,
    Assert(Assertion),
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Capture { index: usize, body: Box<Node> },
    Atomic(Box<Node>),
    Repeat { body: Box<Node>, min: u32, max: Option<u32>, greedy: bool, possessive: bool },
    Backref { target: Target, caseless: Caseless },
    /// A subroutine call or recursion; group 0 is the whole pattern.
    Call(Target),
    Look { behind: bool, negate: bool, atomic: bool, body: Box<Node> },
    Cond { cond: Cond, yes: Box<Node>, no: Box<Node> },
    /// A verb; a name on any verb but (*MARK) and (*SKIP) sets the mark without being one that
    /// (*SKIP:NAME) finds.
    Verb { verb: Verb, name: Option<String> },
    /// `\K`.
    Keep,
    /// `(*sr:...)` and `(*asr:...)`: the body's match must be a script run.
    ScriptRun { atomic: bool, body: Box<Node> },
    /// `(*scan_substring:(groups)...)`: an assertion that matches the body at the start of the first
    /// set group's substring, with the substring's end as the text's end.
    Scan { groups: Vec<Target>, body: Box<Node> },
}

/// Settings made at the start of the pattern, and the search options they set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Settings {
    pub(super) newline: Newline,
    pub(super) bsr_anycrlf: bool,
    pub(super) not_empty: bool,
    pub(super) not_empty_at_start: bool,
    pub(super) no_start_optimize: bool,
    /// `(*NO_AUTO_POSSESS)`: no repeat is made possessive by what follows it.
    pub(super) no_auto_possess: bool,
    /// `(*NO_DOTSTAR_ANCHOR)`: a leading `.*` says nothing of where a match starts.
    pub(super) no_dotstar_anchor: bool,
    /// `(*CASELESS_RESTRICT)`: as `(?r)` from the start.
    pub(super) restrict: bool,
    /// `(*TURKISH_CASING)`: caseless i matches U+0130 and I matches U+0131, not each other.
    pub(super) turkish: bool,
    /// `(*LIMIT_HEAP=n)` in KiB, `(*LIMIT_MATCH=n)` and `(*LIMIT_DEPTH=n)`: they can only lower
    /// Excel's limits.
    pub(super) heap_limit: Option<u32>,
    pub(super) match_limit: Option<u32>,
    pub(super) depth_limit: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Options {
    caseless: bool,
    multiline: bool,
    dotall: bool,
    extended: bool,
    extended_more: bool,
    no_auto_capture: bool,
    ungreedy: bool,
    dupnames: bool,
    restrict: bool,
    ascii_digit: bool,
    ascii_space: bool,
    ascii_word: bool,
    ascii_posix: bool,
    ascii_posix_digit: bool,
    turkish: bool,
}

impl Options {
    fn caseless(&self) -> Caseless {
        Caseless { on: self.caseless, restrict: self.caseless && self.restrict, turkish: self.caseless && self.turkish }
    }
}

pub(super) struct Parsed {
    pub(super) root: Node,
    pub(super) groups: usize,
    /// Each group's name, by number from 1 (index 0 is group 1).
    pub(super) group_names: Vec<Option<String>>,
    pub(super) settings: Settings,
}

const BEHIND_BRANCHES: usize = 2001;
/// PCRE2's default limit on nested parentheses.
const NEST_LIMIT: usize = 250;
/// How deep round brackets stand in each other in one extended class; one deeper does not compile (Excel 16.0.20729).
const ROUND_LIMIT: usize = 13;
/// How many operators this engine reads in one extended class.
const JOIN_LIMIT: usize = 1000;
/// The longest group name PCRE2 reads.
const NAME_LIMIT: usize = 128;

struct Parser<'a> {
    p: &'a [char],
    i: usize,
    groups: usize,
    /// Whether the innermost open assertion is a lookbehind, and the branches measured in them all.
    in_lookbehind: bool,
    behind_branches: usize,
    /// Group names in the order defined, with their numbers.
    names: Vec<(String, usize)>,
    settings: Settings,
    /// Open capturing groups, and `None` where an assertion begins.
    open: Vec<Option<usize>>,
    depth: usize,
    /// The operators of the extended class being read.
    joins: usize,
    /// The round brackets around the reader in one extended class.
    rounds: usize,
}

/// The characters of a group name, in a pattern and in a replacement: letters, `_`, and decimal
/// digits after the first (Excel: "$n\u{b2}" and "$n\u{2160}" insert group n and the character,
/// "$n\u{663}" names a group "n\u{663}").
pub(super) fn is_name_start(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphabetic() || (!ch.is_ascii() && unicode::category_name(ch).starts_with('L'))
}

pub(super) fn is_name_char(ch: char) -> bool {
    is_name_start(ch) || ch.is_ascii_digit() || (!ch.is_ascii() && unicode::category_name(ch) == "Nd")
}

/// What an item of a sequence turned out to be.
enum Atom {
    Node(Node),
    /// The characters of `\Q...\E`: a quantifier after them, or after a `\E` that follows,
    /// applies to the last.
    Quoted(Vec<Node>),
    /// Nothing at all (a comment, `\E`, an empty `\Q\E`): a quantifier after it applies before it.
    Nothing,
    /// An option setting: nothing may be repeated after it.
    Option,
}

/// An escape sequence read in a pattern or class.
enum Escape {
    Char(char),
    Class(Class, bool),
    Node(Node),
    Quote,
    Nothing,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<char> {
        self.p.get(self.i).copied()
    }

    fn peek_at(&self, ahead: usize) -> Option<char> {
        self.p.get(self.i + ahead).copied()
    }

    fn eat(&mut self, ch: char) -> bool {
        if self.peek() == Some(ch) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn eat_str(&mut self, s: &str) -> bool {
        let count = s.chars().count();
        if self.p[self.i..].iter().take(count).copied().eq(s.chars()) && self.i + count <= self.p.len() {
            self.i += count;
            true
        } else {
            false
        }
    }

    fn rest_starts(&self, s: &str) -> bool {
        let count = s.chars().count();
        self.i + count <= self.p.len() && self.p[self.i..self.i + count].iter().copied().eq(s.chars())
    }

    /// The start-of-pattern settings: `(*CR)`, `(*UTF)`, `(*LIMIT_MATCH=n)` and the rest.
    fn start_settings(&mut self) -> Parse<()> {
        while self.rest_starts("(*") {
            let close = self.p[self.i..].iter().position(|&ch| ch == ')');
            let Some(close) = close else { return Ok(()) };
            let word: String = self.p[self.i + 2..self.i + close].iter().collect();
            let limit = ["LIMIT_HEAP=", "LIMIT_MATCH=", "LIMIT_DEPTH=", "LIMIT_RECURSION="]
                .iter()
                .find(|prefix| word.starts_with(**prefix))
                .map(|prefix| (prefix.as_bytes()[6], &word[prefix.len()..]));
            match word.as_str() {
                // The 16-bit library reads (*UTF16) as (*UTF) (Excel: "(*UTF16)a" finds "a",
                // "(*UTF8)a" is #VALUE!).
                "UTF" | "UTF16" | "UCP" | "NO_JIT" => {}
                "NO_DOTSTAR_ANCHOR" => self.settings.no_dotstar_anchor = true,
                // Excel 16.0.20625, cfr2 12-text-functions: with it, ^a+a+c$ over 3,000 a's and a b
                // passes the match limit (#VALUE!); without it the second a+ takes what is left at once.
                "NO_AUTO_POSSESS" => self.settings.no_auto_possess = true,
                "CASELESS_RESTRICT" => self.settings.restrict = true,
                "TURKISH_CASING" => self.settings.turkish = true,
                "NO_START_OPT" => self.settings.no_start_optimize = true,
                "NOTEMPTY" => self.settings.not_empty = true,
                "NOTEMPTY_ATSTART" => self.settings.not_empty_at_start = true,
                "CR" => self.settings.newline = Newline::Cr,
                "LF" => self.settings.newline = Newline::Lf,
                "CRLF" => self.settings.newline = Newline::CrLf,
                "ANY" => self.settings.newline = Newline::Any,
                "ANYCRLF" => self.settings.newline = Newline::AnyCrLf,
                "NUL" => self.settings.newline = Newline::Nul,
                "BSR_ANYCRLF" => self.settings.bsr_anycrlf = true,
                "BSR_UNICODE" => self.settings.bsr_anycrlf = false,
                _ => match limit {
                    Some((kind, digits)) if !digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_digit()) => {
                        // PCRE2 reads the number into 32 bits and refuses one more digit once the
                        // value passes 429,496,728 (Excel: "(*LIMIT_MATCH=4294967289)a" compiles,
                        // "...=4294967290" does not, "...=00000000000000000002" does).
                        let mut value: u32 = 0;
                        for digit in digits.chars() {
                            if value > u32::MAX / 10 - 1 {
                                return Err(Invalid);
                            }
                            value = value * 10 + digit.to_digit(10).expect("a digit");
                        }
                        match kind {
                            b'H' => self.settings.heap_limit = Some(value),
                            b'M' => self.settings.match_limit = Some(value),
                            _ => self.settings.depth_limit = Some(value),
                        }
                    }
                    Some(_) => return Err(Invalid),
                    None => return Ok(()),
                },
            }
            self.i += close + 1;
        }
        Ok(())
    }

    /// Skip white space and `#` comments in extended mode.
    fn skip_extended(&mut self, opts: &Options) {
        if !opts.extended {
            return;
        }
        loop {
            match self.peek() {
                Some(ch) if is_pattern_space(ch) => self.i += 1,
                Some('#') => {
                    // A comment runs to a newline of the pattern's convention (Excel: under
                    // (*CRLF) a lone LF or CR does not end it).
                    while self.peek().is_some() && self.settings.newline.at(self.p, self.i).is_none() {
                        self.i += 1;
                    }
                }
                _ => return,
            }
        }
    }

    /// The branches `|` separates. PCRE2 measures at most 2,001 branches in the lookbehinds of a
    /// pattern, those of the groups inside them too (Excel 16.0.20625, text12c.txt: 2,001 copies of
    /// `(?<!b)`, 1,000 of `(?<!(?:b))` and 667 of `(?<!(?:b|c))` compile, one more is #VALUE!).
    fn alternation(&mut self, outer: Options, branch_reset: bool) -> Parse<Node> {
        let mut opts = outer;
        let start_groups = self.groups;
        let mut most_groups = self.groups;
        let mut alternatives = Vec::new();
        loop {
            alternatives.push(self.sequence(&mut opts)?);
            most_groups = most_groups.max(self.groups);
            if !self.eat('|') {
                break;
            }
            if branch_reset {
                self.groups = start_groups;
            }
        }
        if branch_reset {
            self.groups = most_groups;
        }
        if self.in_lookbehind {
            self.behind_branches += alternatives.len();
            if self.behind_branches > BEHIND_BRANCHES {
                return Err(Invalid);
            }
        }
        Ok(if alternatives.len() == 1 { alternatives.pop().expect("one") } else { Node::Alt(alternatives) })
    }

    fn sequence(&mut self, opts: &mut Options) -> Parse<Node> {
        let mut items: Vec<Node> = Vec::new();
        // Whether the item before a quantifier may be repeated: false at the start and after an
        // option setting.
        let mut repeatable = false;
        loop {
            self.skip_extended(opts);
            match self.peek() {
                None | Some('|') | Some(')') => break,
                _ => {}
            }
            match self.atom(opts)? {
                Atom::Node(node) => {
                    let node = self.quantified(node, opts)?;
                    items.push(node);
                    repeatable = true;
                }
                Atom::Quoted(mut nodes) => {
                    let last = nodes.pop().expect("a quoted character");
                    items.extend(nodes);
                    let last = self.quantified(last, opts)?;
                    items.push(last);
                    repeatable = true;
                }
                Atom::Nothing => {
                    // A quantifier after a comment or `\E` applies to the item before it, white
                    // space between them aside in extended mode (Excel: "(?x)a (?#c) ?b" finds "ab"
                    // in "aab").
                    self.skip_extended(opts);
                    if repeatable && self.at_quantifier()? {
                        let last = items.pop().expect("an item");
                        if matches!(last, Node::Repeat { .. }) {
                            return Err(Invalid);
                        }
                        let node = self.quantified(last, opts)?;
                        items.push(node);
                    }
                }
                Atom::Option => {
                    repeatable = false;
                    if self.at_quantifier()? {
                        return Err(Invalid);
                    }
                }
            }
        }
        Ok(match items.len() {
            0 => Node::Empty,
            1 => items.pop().expect("one"),
            _ => Node::Seq(items),
        })
    }

    /// Whether a quantifier follows (after extended-mode space).
    fn at_quantifier(&mut self) -> Parse<bool> {
        Ok(match self.peek() {
            Some('*' | '+' | '?') => true,
            Some('{') => self.counted_repeat()?.is_some(),
            _ => false,
        })
    }

    /// A counted repeat at a `{`: its bounds and length, or `None` when the brace is a literal.
    /// `{n}`, `{n,}`, `{n,m}` and `{,m}`; spaces and tabs may stand around the numbers and comma.
    fn counted_repeat(&self) -> Parse<Option<(u32, Option<u32>, usize)>> {
        let p = &self.p[self.i..];
        let mut at = 1;
        let skip = |at: &mut usize| {
            while matches!(p.get(*at), Some(' ' | '\t')) {
                *at += 1;
            }
        };
        let number = |at: &mut usize| -> Option<Parse<u32>> {
            let start = *at;
            while p.get(*at).is_some_and(char::is_ascii_digit) {
                *at += 1;
            }
            (*at > start).then(|| {
                let text: String = p[start..*at].iter().collect();
                text.parse::<u32>().ok().filter(|&n| n <= 65_535).ok_or(Invalid)
            })
        };
        skip(&mut at);
        let low = number(&mut at);
        skip(&mut at);
        let (min, max) = match p.get(at) {
            Some('}') => match low {
                Some(low) => {
                    let low = low?;
                    (low, Some(low))
                }
                None => return Ok(None),
            },
            Some(',') => {
                at += 1;
                skip(&mut at);
                let high = number(&mut at);
                skip(&mut at);
                if p.get(at) != Some(&'}') {
                    return Ok(None);
                }
                match (low, high) {
                    (None, None) => return Ok(None),
                    (low, high) => {
                        let low = low.transpose()?.unwrap_or(0);
                        let high = high.transpose()?;
                        if high.is_some_and(|high| high < low) {
                            return Err(Invalid);
                        }
                        (low, high)
                    }
                }
            }
            _ => return Ok(None),
        };
        Ok(Some((min, max, at + 1)))
    }

    /// The item with any quantifier after it.
    fn quantified(&mut self, node: Node, opts: &Options) -> Parse<Node> {
        self.skip_extended(opts);
        let (min, max, length) = match self.peek() {
            Some('*') => (0, None, 1),
            Some('+') => (1, None, 1),
            Some('?') => (0, Some(1), 1),
            Some('{') => match self.counted_repeat()? {
                Some(repeat) => repeat,
                None => return Ok(node),
            },
            _ => return Ok(node),
        };
        self.i += length;
        let mut greedy = !opts.ungreedy;
        let mut possessive = false;
        // In extended mode white space may stand between a quantifier and its `?` or `+` (Excel:
        // "(?x)a+ +b" and "(?x)a{2} ?b" find "aab", "(?x)a+ ?b" finds "ab" in "abb").
        self.skip_extended(opts);
        match self.peek() {
            Some('?') => {
                self.i += 1;
                greedy = !greedy;
            }
            Some('+') => {
                self.i += 1;
                possessive = true;
                greedy = true;
            }
            _ => {}
        }
        // The quantifier is kept as written, which the compiled length counts; how a repeated
        // assertion or (*ACCEPT) matches is `compile::as_matched`.
        let node = match node {
            Node::Assert(_) | Node::Keep | Node::Empty => return Err(Invalid),
            Node::Verb { verb: Verb::Accept(_), .. } => Node::Repeat { body: Box::new(node), min, max, greedy, possessive },
            Node::Verb { .. } => return Err(Invalid),
            node => Node::Repeat { body: Box::new(node), min, max, greedy, possessive },
        };
        // A further quantifier straight after (other than the lazy and possessive marks) does not
        // compile.
        self.skip_extended(opts);
        if matches!(self.peek(), Some('*' | '+' | '?')) || (self.peek() == Some('{') && self.counted_repeat()?.is_some()) {
            return Err(Invalid);
        }
        Ok(node)
    }

    fn literal(&self, ch: char, opts: &Options) -> Node {
        Node::Char { ch, caseless: opts.caseless() }
    }

    fn atom(&mut self, opts: &mut Options) -> Parse<Atom> {
        let ch = self.peek().expect("a character");
        self.i += 1;
        Ok(Atom::Node(match ch {
            '.' => {
                if opts.dotall {
                    Node::AnyChar
                } else {
                    Node::NotNewline
                }
            }
            '^' => Node::Assert(if opts.multiline { Assertion::StartLine } else { Assertion::Start }),
            '$' => Node::Assert(if opts.multiline { Assertion::EndLine } else { Assertion::EndOrFinalNewline }),
            '[' => self.class(opts)?,
            '(' => return self.group(opts),
            '\\' => match self.escape(opts, false)? {
                Escape::Char(ch) => self.literal(ch, opts),
                Escape::Class(class, negated) => {
                    let mut set = Set::of(class, negated);
                    set.caseless = opts.caseless();
                    Node::Set(Box::new(set))
                }
                Escape::Node(node) => node,
                Escape::Quote => return self.quoted(opts),
                Escape::Nothing => return Ok(Atom::Nothing),
            },
            '*' | '+' | '?' => return Err(Invalid),
            '{' if self.at_counted_brace()? => return Err(Invalid),
            ch => self.literal(ch, opts),
        }))
    }

    fn at_counted_brace(&mut self) -> Parse<bool> {
        self.i -= 1;
        let counted = self.counted_repeat()?.is_some();
        self.i += 1;
        Ok(counted)
    }

    /// The literal characters after `\Q`, to `\E` or the end of the pattern.
    fn quoted(&mut self, opts: &Options) -> Parse<Atom> {
        let mut items = Vec::new();
        while let Some(ch) = self.peek() {
            if ch == '\\' && self.peek_at(1) == Some('E') {
                self.i += 2;
                break;
            }
            self.i += 1;
            items.push(self.literal(ch, opts));
        }
        Ok(match items.len() {
            0 => Atom::Nothing,
            1 => Atom::Node(items.pop().expect("one")),
            _ => Atom::Quoted(items),
        })
    }

    /// A group name and the delimiter that ends it.
    fn name(&mut self, end: char) -> Parse<String> {
        let start = self.i;
        match self.peek() {
            Some(ch) if is_name_start(ch) => {}
            _ => return Err(Invalid),
        }
        while self.peek().is_some_and(is_name_char) {
            self.i += 1;
        }
        let name: String = self.p[start..self.i].iter().collect();
        if self.p[start..self.i].iter().map(|ch| ch.len_utf16()).sum::<usize>() > NAME_LIMIT || !self.eat(end) {
            return Err(Invalid);
        }
        Ok(name)
    }

    /// A name in braces after `\k{` or `\g{`, spaces allowed around it (Excel: "\k{ n }" and
    /// "\g{ n }" find group n; "\k< n >" is #VALUE!).
    fn braced_name(&mut self) -> Parse<String> {
        while self.peek() == Some(' ') {
            self.i += 1;
        }
        let start = self.i;
        let close = self.p[start..].iter().position(|&ch| ch == '}').ok_or(Invalid)?;
        let mut end = start + close;
        while end > start && self.p[end - 1] == ' ' {
            end -= 1;
        }
        let inner = &self.p[start..end];
        if inner.is_empty() || !is_name_start(inner[0]) || !inner.iter().all(|&ch| is_name_char(ch)) || inner.iter().map(|ch| ch.len_utf16()).sum::<usize>() > NAME_LIMIT {
            return Err(Invalid);
        }
        self.i = start + close + 1;
        Ok(inner.iter().collect())
    }

    /// A signed group number for a relative or absolute reference: the group it names.
    fn group_number(&mut self, allow_plus: bool) -> Parse<Option<usize>> {
        let sign = match self.peek() {
            Some('+') if allow_plus => Some(1),
            Some('-') => Some(-1),
            _ => None,
        };
        let start = self.i + usize::from(sign.is_some());
        let mut end = start;
        while self.p.get(end).is_some_and(char::is_ascii_digit) {
            end += 1;
        }
        if end == start {
            return Ok(None);
        }
        let text: String = self.p[start..end].iter().collect();
        let n: usize = text.parse().map_err(|_| Invalid)?;
        self.i = end;
        let group = match sign {
            None => n,
            Some(_) if n == 0 => return Err(Invalid),
            Some(1) => self.groups.saturating_add(n),
            Some(_) => {
                if n > self.groups {
                    return Err(Invalid);
                }
                self.groups + 1 - n
            }
        };
        if group > 65_535 {
            return Err(Invalid);
        }
        Ok(Some(group))
    }

    fn escape(&mut self, opts: &Options, in_class: bool) -> Parse<Escape> {
        let Some(ch) = self.peek() else { return Err(Invalid) };
        self.i += 1;
        let caseless = opts.caseless();
        Ok(match ch {
            'a' => Escape::Char('\u{7}'),
            'e' => Escape::Char('\u{1b}'),
            'f' => Escape::Char('\u{c}'),
            'n' => Escape::Char('\n'),
            'r' => Escape::Char('\r'),
            't' => Escape::Char('\t'),
            'c' => {
                let Some(next) = self.peek() else { return Err(Invalid) };
                if !(' '..='~').contains(&next) {
                    return Err(Invalid);
                }
                self.i += 1;
                Escape::Char(char::from((next.to_ascii_uppercase() as u8) ^ 0x40))
            }
            '0' => {
                // \0 needs one or two octal digits after it (Excel: "\00" compiles, "\0" and "\08"
                // are #VALUE!).
                let mut value = 0u32;
                let mut digits = 0;
                while digits < 2 {
                    match self.peek() {
                        Some(d @ '0'..='7') => {
                            value = value * 8 + d.to_digit(8).expect("octal");
                            digits += 1;
                            self.i += 1;
                        }
                        _ => break,
                    }
                }
                if digits == 0 {
                    return Err(Invalid);
                }
                Escape::Char(char::from_u32(value).expect("a code point"))
            }
            '1'..='9' => {
                // Python's rule (PCRE2_EXTRA_PYTHON_OCTAL): three octal digits are a character up
                // to \377, and otherwise all the decimal digits are a backreference (Excel: "\101"
                // is A, "\777", "\12" and "\109" are #VALUE!, "\012" is LF; r14 s15: after ten
                // groups "\109" is #VALUE!, after 109 it is group 109).
                let start = self.i - 1;
                if let Some(value) = octal_triple(&self.p[start..]) {
                    if value > 0o377 {
                        return Err(Invalid);
                    }
                    self.i = start + 3;
                    return Ok(Escape::Char(char::from_u32(value).expect("a code point")));
                }
                if in_class {
                    // In a class \8 and \9 are digits and other digits are up to three octal ones
                    // (Excel: "[\1]" holds U+0001, "[\12]" LF, "[\8]" 8).
                    if matches!(ch, '8' | '9') {
                        return Ok(Escape::Char(ch));
                    }
                    let digits: Vec<u32> = self.p[start..].iter().take(3).map_while(|d| d.to_digit(8)).collect();
                    self.i = start + digits.len();
                    return Ok(Escape::Char(char::from_u32(digits.iter().fold(0, |v, d| v * 8 + d)).expect("a code point")));
                }
                let mut number = ch.to_digit(10).expect("a digit") as usize;
                while let Some(d) = self.peek().and_then(|d| d.to_digit(10)) {
                    number = number.saturating_mul(10).saturating_add(d as usize);
                    self.i += 1;
                }
                let target = Target::Number(number);
                return Ok(Escape::Node(Node::Backref { target, caseless }));
            }
            'o' => {
                if !self.eat('{') {
                    return Err(Invalid);
                }
                Escape::Char(self.braced_code(8)?)
            }
            'x' => {
                if self.eat('{') {
                    Escape::Char(self.braced_code(16)?)
                } else {
                    // One or two hexadecimal digits; none does not compile (Excel: "\x" is #VALUE!).
                    let mut value = 0u32;
                    let mut digits = 0;
                    while digits < 2 {
                        match self.peek().and_then(|d| d.to_digit(16)) {
                            Some(d) => {
                                value = value * 16 + d;
                                digits += 1;
                                self.i += 1;
                            }
                            None => break,
                        }
                    }
                    if digits == 0 {
                        return Err(Invalid);
                    }
                    Escape::Char(char::from_u32(value).expect("a code point"))
                }
            }
            'N' if self.peek() == Some('{') && self.p[self.i + 1..].iter().skip_while(|&&c| c == ' ').take(2).copied().eq(['U', '+']) => {
                // Spaces may follow the brace, not the U+ (Excel: "\N{ U+61}" is a, "\N{U+ 61}" is
                // #VALUE!).
                self.i += 1;
                while self.peek() == Some(' ') {
                    self.i += 1;
                }
                self.i += 2;
                if self.peek() == Some(' ') {
                    return Err(Invalid);
                }
                Escape::Char(self.braced_code(16)?)
            }
            'N' if self.peek() == Some('{') && self.counted_repeat_here()? => Escape::Node(Node::NotNewline),
            'N' if self.peek() == Some('{') => return Err(Invalid),
            'N' if in_class => return Err(Invalid),
            'N' => Escape::Node(Node::NotNewline),
            'd' | 'D' => Escape::Class(Class::Digit { ascii: opts.ascii_digit }, ch == 'D'),
            's' | 'S' => Escape::Class(Class::Space { ascii: opts.ascii_space }, ch == 'S'),
            'w' | 'W' => Escape::Class(Class::Word { ascii: opts.ascii_word }, ch == 'W'),
            'h' | 'H' => Escape::Class(Class::HorizontalSpace, ch == 'H'),
            'v' | 'V' => Escape::Class(Class::VerticalSpace, ch == 'V'),
            'p' | 'P' => {
                let (class, negated) = self.property(opts)?;
                Escape::Class(class, negated != (ch == 'P'))
            }
            'b' if in_class => Escape::Char('\u{8}'),
            'Q' => Escape::Quote,
            'E' => Escape::Nothing,
            _ if in_class && ch.is_ascii_alphanumeric() => return Err(Invalid),
            'b' => Escape::Node(Node::Assert(Assertion::WordBoundary { ascii: opts.ascii_word })),
            'B' => Escape::Node(Node::Assert(Assertion::NotWordBoundary { ascii: opts.ascii_word })),
            'A' => Escape::Node(Node::Assert(Assertion::Start)),
            'Z' => Escape::Node(Node::Assert(Assertion::EndOrFinalNewline)),
            'z' => Escape::Node(Node::Assert(Assertion::End)),
            'G' => Escape::Node(Node::Assert(Assertion::SearchStart)),
            'K' => {
                // \K is not allowed in an assertion (PCRE2 10.38 and later).
                if self.open.contains(&None) {
                    return Err(Invalid);
                }
                Escape::Node(Node::Keep)
            }
            'R' => Escape::Node(Node::Linebreak { anycrlf: self.settings.bsr_anycrlf }),
            'X' => Escape::Node(Node::Grapheme),
            // Excel's PCRE2 refuses \C (PCRE2_NEVER_BACKSLASH_C): "x\Cy" is #VALUE!.
            'C' => return Err(Invalid),
            'g' => Escape::Node(self.g_reference(caseless)?),
            'k' => {
                let end = match self.peek() {
                    Some('<') => '>',
                    Some('\'') => '\'',
                    Some('{') => '}',
                    _ => return Err(Invalid),
                };
                self.i += 1;
                let name = if end == '}' { self.braced_name()? } else { self.name(end)? };
                Escape::Node(Node::Backref { target: Target::Name(name), caseless })
            }
            ch if ch.is_ascii_alphanumeric() => return Err(Invalid),
            ch => Escape::Char(ch),
        })
    }

    fn counted_repeat_here(&mut self) -> Parse<bool> {
        Ok(self.counted_repeat()?.is_some())
    }

    /// The code point inside `\x{...}`, `\o{...}` or `\N{U+...}`, its brace already read.
    fn braced_code(&mut self, radix: u32) -> Parse<char> {
        let mut value = 0u64;
        let mut digits = 0;
        while self.peek() == Some(' ') {
            self.i += 1;
        }
        while let Some(d) = self.peek().and_then(|d| d.to_digit(radix)) {
            value = (value * u64::from(radix) + u64::from(d)).min(u64::from(u32::MAX));
            digits += 1;
            self.i += 1;
        }
        while self.peek() == Some(' ') {
            self.i += 1;
        }
        if digits == 0 || !self.eat('}') {
            return Err(Invalid);
        }
        u32::try_from(value).ok().and_then(char::from_u32).ok_or(Invalid)
    }

    /// `\g` references: `\gn`, `\g{n}`, `\g-n`, `\g{-n}` and `\g{name}` are backreferences;
    /// `\g<...>` and `\g'...'` are subroutine calls.
    fn g_reference(&mut self, caseless: Caseless) -> Parse<Node> {
        match self.peek() {
            Some(open @ ('<' | '\'')) => {
                self.i += 1;
                let end = if open == '<' { '>' } else { '\'' };
                if let Some(group) = self.group_number(true)? {
                    if !self.eat(end) {
                        return Err(Invalid);
                    }
                    let target = Target::Number(group);
                    return Ok(Node::Call(target));
                }
                let name = self.name(end)?;
                Ok(Node::Call(Target::Name(name)))
            }
            Some('{') => {
                self.i += 1;
                // Spaces may stand inside the braces around a number (Excel: "(a)\g{ 1 }" finds "aa").
                let start = self.i;
                while self.peek() == Some(' ') {
                    self.i += 1;
                }
                let number = self.group_number(true)?;
                if number.is_some() {
                    while self.peek() == Some(' ') {
                        self.i += 1;
                    }
                } else {
                    self.i = start;
                }
                if let Some(group) = number {
                    if group == 0 || !self.eat('}') {
                        return Err(Invalid);
                    }
                    let target = Target::Number(group);
                    return Ok(Node::Backref { target, caseless });
                }
                let name = self.braced_name()?;
                Ok(Node::Backref { target: Target::Name(name), caseless })
            }
            _ => match self.group_number(false)? {
                Some(group) if group > 0 => {
                    let target = Target::Number(group);
                    Ok(Node::Backref { target, caseless })
                }
                _ => Err(Invalid),
            },
        }
    }

    /// `\p` and `\P`: the property and whether `^` negated it.
    fn property(&mut self, opts: &Options) -> Parse<(Class, bool)> {
        let text: String = if self.eat('{') {
            let close = self.p[self.i..].iter().position(|&ch| ch == '}').ok_or(Invalid)?;
            let text = self.p[self.i..self.i + close].iter().collect();
            self.i += close + 1;
            text
        } else {
            let Some(ch) = self.peek() else { return Err(Invalid) };
            self.i += 1;
            ch.to_string()
        };
        // The name is read loosely, so spaces, hyphens and underscores before the `^` are
        // passed over too (Excel: "\p{ ^Ll}", "\p{_^Ll}" and "\p{ ^ Ll}" are \P{Ll}).
        let text = text.trim_start_matches([' ', '-', '_']).to_string();
        let (negated, text) = match text.strip_prefix('^') {
            Some(rest) => (true, rest.to_string()),
            None => (false, text),
        };
        Ok((property_class(&text, opts.caseless)?, negated))
    }

    /// A bracketed class, after its `[`.
    fn class(&mut self, opts: &Options) -> Parse<Node> {
        // [[:<:]] and [[:>:]] are word boundaries (Excel: "(?aW)a[[:>:]]" finds "a" before "é").
        if self.eat_str("[:<:]]") {
            return Ok(Node::Assert(Assertion::WordStart { ascii: opts.ascii_word }));
        }
        if self.eat_str("[:>:]]") {
            return Ok(Node::Assert(Assertion::WordEnd { ascii: opts.ascii_word }));
        }
        // POSIX class syntax standing alone is not a class of its letters (Excel: "[:alpha:]" is
        // #VALUE!).
        if matches!(self.peek(), Some(':' | '.' | '=')) {
            self.i -= 1;
            let posix_like = self.posix_closes();
            self.i += 1;
            if posix_like {
                return Err(Invalid);
            }
        }
        let set = self.class_body(opts, true)?;
        Ok(one_character(&set).unwrap_or(Node::Set(Box::new(set))))
    }

    /// The set operator at the cursor inside a class, if one is there.
    fn set_operator(&self) -> Option<SetOp> {
        let op = match (self.peek()?, self.peek_at(1)?) {
            ('&', '&') => SetOp::Intersection,
            ('-', '-') => SetOp::Difference,
            ('~', '~') => SetOp::SymmetricDifference,
            ('|', '|') => SetOp::Union,
            _ => return None,
        };
        Some(op)
    }

    /// A class after its `[`, through its `]`, in the UTS #18 syntax Excel's PCRE2 reads
    /// (PCRE2_ALT_EXTENDED_CLASS): a `[` that does not open a POSIX class opens a nested class,
    /// and `&&`, `--`, `~~` and `||` combine the operands around them, each operand one or more
    /// items. One kind of operator per class, and none at either end (Excel: "[a-z--aeiou]" holds
    /// b and not e, "[[a][b]]" holds b, "[a[]", "[%--]" and "[a-z--[b]&&[a-c]]" are #VALUE!).
    ///
    /// An operand of a Perl extended class (`uts18` false) is a plain class, where `[` and the
    /// operators are characters (Excel 16.0.20625, 2026-12-20, sweep280 text/round17/rx ns5 and
    /// pp1: "(?[[a[b]])" holds [ and a, "(?[[[]])" holds [, "(?[[a&&b]])" holds &, "(?[[a~~b]])"
    /// ~ and "(?[[a||b]])" |, "(?[[a[^b]])" holds ^ and not c, "(?[[^a[]])" holds neither [ nor
    /// a; "(?[[a[b]]])" and "(?[[a[b]+[c]]])", whose class ends at the first `]`, are #VALUE!).
    fn class_body(&mut self, opts: &Options, uts18: bool) -> Parse<Set> {
        let negated = self.eat('^');
        let mut operands: Vec<Vec<Item>> = Vec::new();
        let mut op: Option<SetOp> = None;
        let mut items: Vec<Item> = Vec::new();
        // The last item, when it may start a range.
        let mut last_char: Option<char> = None;
        let mut first = true;
        let mut quoting = false;
        loop {
            let Some(ch) = self.peek() else { return Err(Invalid) };
            if quoting {
                if ch == '\\' && self.peek_at(1) == Some('E') {
                    self.i += 2;
                    quoting = false;
                    continue;
                }
                self.i += 1;
                self.class_char(ch, &mut items, &mut last_char, opts, true, uts18)?;
                first = false;
                continue;
            }
            if ch == ']' && !first {
                self.i += 1;
                break;
            }
            if opts.extended_more && matches!(ch, ' ' | '\t') {
                self.i += 1;
                continue;
            }
            first = false;
            if let Some(found) = self.set_operator().filter(|_| uts18) {
                if items.is_empty() || op.is_some_and(|known| known != found) {
                    return Err(Invalid);
                }
                op = Some(found);
                operands.push(std::mem::take(&mut items));
                last_char = None;
                self.i += 2;
                continue;
            }
            if ch == '[' && (uts18 || matches!(self.peek_at(1), Some(':' | '.' | '=')) && self.posix_closes()) {
                if matches!(self.peek_at(1), Some(':' | '.' | '=')) && self.posix_closes() {
                    if self.peek_at(1) != Some(':') {
                        return Err(Invalid);
                    }
                    let class = self.posix(opts)?;
                    // A dash after a POSIX class that does not end the class does not compile
                    // (Excel: "[[:alpha:]-z]" is #VALUE!, "[[:alpha:]-]" matches "-").
                    if self.peek() == Some('-') && self.peek_at(1) != Some(']') && self.set_operator().is_none() {
                        return Err(Invalid);
                    }
                    items.push(class);
                } else {
                    self.depth += 1;
                    if self.depth > NEST_LIMIT {
                        return Err(Invalid);
                    }
                    self.i += 1;
                    let nested = self.class_body(opts, true)?;
                    self.depth -= 1;
                    items.push(Item::Nested(Box::new(nested)));
                }
                last_char = None;
                continue;
            }
            if ch == '\\' {
                self.i += 1;
                match self.escape(opts, true)? {
                    Escape::Char(c) => quoting = self.class_char(c, &mut items, &mut last_char, opts, true, uts18)?,
                    Escape::Class(class, negated) => {
                        if self.peek() == Some('-') && !matches!(self.peek_at(1), Some(']') | None) && self.set_operator().is_none() {
                            return Err(Invalid);
                        }
                        items.push(Item::Class { class, negated });
                        last_char = None;
                    }
                    Escape::Quote => quoting = true,
                    Escape::Nothing => {}
                    Escape::Node(_) => return Err(Invalid),
                }
                continue;
            }
            self.i += 1;
            quoting = self.class_char(ch, &mut items, &mut last_char, opts, false, uts18)?;
        }
        if op.is_some() && items.is_empty() {
            return Err(Invalid);
        }
        operands.push(items);
        Ok(Set { bracketed: true, negated, operands, op: op.unwrap_or(SetOp::Union), caseless: opts.caseless(), extended: false })
    }

    /// A Perl extended class after its `(?[`, through its `])`: bracketed classes, escapes such as
    /// `\d` and `\p{L}`, and POSIX classes, combined by `!` (tightest), `&`, and `+`, `|`, `-` and
    /// `^` (left to right), with parentheses; white space is ignored (Excel: "(?[ [a] + [b] & [b]
    /// ])" holds a, "(?[ [a] - [b] - [a] ])" does not, "(?[ \w & ! \d ])" holds a and not 1, "(?[ a
    /// ])" and "(?[ [a] [b] ])" are #VALUE!).
    ///
    /// The result is marked as PCRE2 compiles it: a root with the expression as its one operand,
    /// whose operators and `!` are sets marked extended over their operands, and whose operands
    /// are plain classes. One escape or POSIX class standing alone (`(?[\d])`, `(?[\v])`,
    /// `(?[ [:digit:] ])`) is that class in brackets, no extended class (Excel: `(?[\d])` and
    /// `(?[[:alpha:]])` compile to 7 units, `(?[(\d)])` and `(?[[\d]])` to 10; sweep280 text/r10
    /// ecl/posix1.txt).
    fn perl_class(&mut self, opts: &Options) -> Parse<Set> {
        let inner = Options { extended_more: true, ..*opts };
        self.skip_perl_space();
        let lone_escape = self.peek() == Some('\\')
            || (self.peek() == Some('[') && self.peek_at(1) == Some(':') && self.posix_closes());
        self.joins = 0;
        self.rounds = 0;
        let set = self.perl_union(&inner)?;
        self.skip_perl_space();
        if !self.eat_str("])") {
            return Err(Invalid);
        }
        if lone_escape && !set.extended {
            return Ok(set);
        }
        Ok(Set { bracketed: true, negated: false, operands: vec![vec![Item::Nested(Box::new(set))]], op: SetOp::Union, caseless: opts.caseless(), extended: true })
    }

    fn skip_perl_space(&mut self) {
        while self.peek().is_some_and(is_pattern_space) {
            self.i += 1;
        }
    }

    fn perl_union(&mut self, opts: &Options) -> Parse<Set> {
        let mut left = self.perl_intersection(opts)?;
        loop {
            self.skip_perl_space();
            let op = match self.peek() {
                Some('+' | '|') => SetOp::Union,
                Some('-') => SetOp::Difference,
                Some('^') => SetOp::SymmetricDifference,
                _ => return Ok(left),
            };
            self.i += 1;
            self.joined()?;
            let right = self.perl_intersection(opts)?;
            left = Set::combine(op, left, right, opts.caseless());
        }
    }

    fn perl_intersection(&mut self, opts: &Options) -> Parse<Set> {
        let mut left = self.perl_factor(opts)?;
        loop {
            self.skip_perl_space();
            if self.peek() != Some('&') {
                return Ok(left);
            }
            self.i += 1;
            self.joined()?;
            let right = self.perl_factor(opts)?;
            left = Set::combine(SetOp::Intersection, left, right, opts.caseless());
        }
    }

    /// One `!` more before an operand. How many PCRE2 lets stand there is not measured.
    fn deeper(&mut self) -> Parse<()> {
        self.depth += 1;
        if self.depth > NEST_LIMIT { Err(PatternError::Unsupported) } else { Ok(()) }
    }

    /// Each operator holds what stands before it one level deeper, and what reads the sets goes down by recursion.
    fn joined(&mut self) -> Parse<()> {
        self.joins += 1;
        if self.joins > JOIN_LIMIT { Err(PatternError::Unsupported) } else { Ok(()) }
    }

    fn perl_factor(&mut self, opts: &Options) -> Parse<Set> {
        self.skip_perl_space();
        match self.peek() {
            Some('!') => {
                self.i += 1;
                self.deeper()?;
                let inner = self.perl_factor(opts)?;
                self.depth -= 1;
                Ok(Set { bracketed: true, negated: true, operands: vec![vec![Item::Nested(Box::new(inner))]], op: SetOp::Union, caseless: opts.caseless(), extended: true })
            }
            Some('(') => {
                self.i += 1;
                self.rounds += 1;
                if self.rounds > ROUND_LIMIT {
                    return Err(Invalid);
                }
                let inner = self.perl_union(opts)?;
                self.rounds -= 1;
                self.skip_perl_space();
                if !self.eat(')') {
                    return Err(Invalid);
                }
                Ok(inner)
            }
            Some('[') => {
                if matches!(self.peek_at(1), Some(':')) && self.posix_closes() {
                    let item = self.posix(opts)?;
                    return Ok(Set { bracketed: true, negated: false, operands: vec![vec![item]], op: SetOp::Union, caseless: opts.caseless(), extended: false });
                }
                self.i += 1;
                self.class_body(opts, false)
            }
            Some('\\') => {
                self.i += 1;
                match self.escape(opts, true)? {
                    Escape::Class(class, negated) => Ok(Set { bracketed: true, negated: false, operands: vec![vec![Item::Class { class, negated }]], op: SetOp::Union, caseless: opts.caseless(), extended: false }),
                    _ => Err(Invalid),
                }
            }
            _ => Err(Invalid),
        }
    }

    /// Whether the `[:`, `[.` or `[=` at the cursor is closed by the matching `:]`, `.]` or `=]`.
    fn posix_closes(&self) -> bool {
        let kind = self.p[self.i + 1];
        let mut at = self.i + 2;
        while let Some(&ch) = self.p.get(at) {
            if ch == ']' && at > self.i + 2 && self.p[at - 1] == kind {
                return true;
            }
            if ch == '\\' || ch == '[' || (ch == ']' && self.p[at - 1] != kind) {
                return false;
            }
            at += 1;
        }
        false
    }

    /// One character of a class: alone, or the end of a range begun by the one before and a dash.
    /// One character of a class, or the end of a range it starts. True when the range's end was
    /// quoted and the quote goes on.
    fn class_char(&mut self, ch: char, items: &mut Vec<Item>, last_char: &mut Option<char>, opts: &Options, literal: bool, uts18: bool) -> Parse<bool> {
        if ch == '-' && !literal {
            if let Some(start) = *last_char {
                // An empty quote after the dash is nothing (Excel: "[a-\Q\Ez]" holds m, "[a-\Q\E]"
                // holds a and -).
                while self.rest_starts("\\Q\\E") {
                    self.i += 4;
                }
                // A range, unless the dash ends the class (white space before the `]` aside in
                // `(?xx)`), or, in the UTS #18 syntax, starts an operator or comes before a nested
                // class (Excel: "[A-[z]]" holds A, - and z, "(?xx)[A- ]" holds A and -; in a Perl
                // class operand "(?[[a--]])" is #VALUE!, a range from a down to -).
                let mut next = self.i;
                while opts.extended_more && matches!(self.p.get(next), Some(' ' | '\t')) {
                    next += 1;
                }
                let nested = self.peek() == Some('[') && !(matches!(self.peek_at(1), Some(':' | '.' | '=')) && self.posix_closes());
                if self.p.get(next) != Some(&']') && !(uts18 && (nested || self.p.get(next) == Some(&'-'))) {
                    let (end, quoted) = self.range_end(opts)?;
                    if end < start {
                        return Err(Invalid);
                    }
                    items.pop();
                    items.push(Item::Range(start, end));
                    *last_char = None;
                    return Ok(quoted);
                }
            }
        }
        items.push(Item::Char(ch));
        *last_char = Some(ch);
        Ok(false)
    }

    /// The character that ends a range, after its dash, and whether it opened a quote that goes
    /// on: a quote's first character ends the range as written, white space too (Excel:
    /// "[a-\Qzy\E]" holds m and y, "[a-\Q\x{7a}\E]" and "(?x)[a-\Q z\E]" are #VALUE!, as their
    /// ends come before a).
    fn range_end(&mut self, opts: &Options) -> Parse<(char, bool)> {
        if opts.extended_more {
            while matches!(self.peek(), Some(' ' | '\t')) {
                self.i += 1;
            }
        }
        let Some(ch) = self.peek() else { return Err(Invalid) };
        if ch == '[' && matches!(self.peek_at(1), Some(':' | '.' | '=')) && self.posix_closes() {
            return Err(Invalid);
        }
        self.i += 1;
        if ch == '\\' {
            return match self.escape(opts, true)? {
                Escape::Char(c) => Ok((c, false)),
                Escape::Quote => {
                    let Some(quoted) = self.peek() else { return Err(Invalid) };
                    self.i += 1;
                    Ok((quoted, true))
                }
                _ => Err(Invalid),
            };
        }
        Ok((ch, false))
    }

    /// A POSIX class `[:name:]` or `[:^name:]`, at its `[`.
    fn posix(&mut self, opts: &Options) -> Parse<Item> {
        self.i += 2;
        let negated = self.eat('^');
        let start = self.i;
        while self.peek().is_some_and(|ch| ch.is_ascii_lowercase()) {
            self.i += 1;
        }
        let name: String = self.p[start..self.i].iter().collect();
        if !self.eat_str(":]") {
            return Err(Invalid);
        }
        let ascii = opts.ascii_posix;
        let ascii_digit = ascii || opts.ascii_posix_digit;
        // Caseless, the ASCII [:upper:] and [:lower:] hold every ASCII letter, and their negations
        // none; the Unicode ones keep to their category (Excel: "(?aP)(?i)[[:lower:]]" matches "A",
        // "(?aP)(?i)[[:^upper:]]" matches neither "A" nor "a", "(?i)[[:upper:]]" does not match "a").
        let name = if ascii && opts.caseless && matches!(name.as_str(), "upper" | "lower") { "alpha".to_string() } else { name };
        let class = match name.as_str() {
            "alnum" if !ascii => Class::Alnum,
            "alpha" if !ascii => Class::Categories(unicode::category_mask("L")),
            "blank" if !ascii => Class::HorizontalSpace,
            "cntrl" if !ascii => Class::Categories(unicode::category_mask("Cc")),
            "digit" if !ascii_digit => Class::Categories(unicode::category_mask("Nd")),
            "graph" if !ascii => Class::Graph,
            "lower" if !ascii => Class::Categories(unicode::category_mask("Ll")),
            "print" if !ascii => Class::Print,
            "punct" if !ascii => Class::Punct,
            "space" if !ascii => Class::Space { ascii: false },
            "upper" if !ascii => Class::Categories(unicode::category_mask("Lu")),
            "word" if !ascii => Class::Word { ascii: false },
            "xdigit" => Class::HexDigit { fullwidth: !ascii_digit },
            "alnum" => Class::Ascii(AsciiClass::Alnum),
            "alpha" => Class::Ascii(AsciiClass::Alpha),
            "ascii" => Class::Ascii(AsciiClass::Ascii),
            "blank" => Class::Ascii(AsciiClass::Blank),
            "cntrl" => Class::Ascii(AsciiClass::Cntrl),
            "digit" => Class::Ascii(AsciiClass::Digit),
            "graph" => Class::Ascii(AsciiClass::Graph),
            "lower" => Class::Ascii(AsciiClass::Lower),
            "print" => Class::Ascii(AsciiClass::Print),
            "punct" => Class::Ascii(AsciiClass::Punct),
            "space" => Class::Ascii(AsciiClass::Space),
            "upper" => Class::Ascii(AsciiClass::Upper),
            "word" => Class::Ascii(AsciiClass::Word),
            _ => return Err(Invalid),
        };
        Ok(Item::Class { class, negated })
    }

    /// A group after its `(`.
    fn group(&mut self, opts: &mut Options) -> Parse<Atom> {
        self.depth += 1;
        if self.depth > NEST_LIMIT {
            return Err(Invalid);
        }
        let atom = self.group_body(opts);
        self.depth -= 1;
        atom
    }

    /// The body of a group and its `)`.
    fn closed(&mut self, opts: Options, branch_reset: bool) -> Parse<Node> {
        let body = self.alternation(opts, branch_reset)?;
        if !self.eat(')') {
            return Err(Invalid);
        }
        Ok(body)
    }

    fn capture(&mut self, opts: Options, name: Option<String>) -> Parse<Node> {
        self.groups += 1;
        let index = self.groups;
        if let Some(name) = name {
            let same_number = self.names.iter().any(|(known, number)| *known == name && *number == index);
            let other_number = self.names.iter().any(|(known, number)| *known == name && *number != index);
            let renamed = self.names.iter().any(|(known, number)| *known != name && *number == index);
            if (other_number && !opts.dupnames) || renamed {
                return Err(Invalid);
            }
            if !same_number {
                self.names.push((name, index));
            }
        }
        self.open.push(Some(index));
        let body = self.closed(opts, false);
        self.open.pop();
        Ok(Node::Capture { index, body: Box::new(body?) })
    }

    fn assertion(&mut self, opts: Options, behind: bool, negate: bool, atomic: bool) -> Parse<Node> {
        self.open.push(None);
        let outer = std::mem::replace(&mut self.in_lookbehind, behind);
        let body = self.closed(opts, false);
        self.in_lookbehind = outer;
        self.open.pop();
        Ok(Node::Look { behind, negate, atomic, body: Box::new(body?) })
    }

    fn group_body(&mut self, opts: &mut Options) -> Parse<Atom> {
        let inner = *opts;
        if self.eat('*') {
            return self.starred(inner);
        }
        if !self.eat('?') {
            if opts.no_auto_capture {
                return Ok(Atom::Node(kept_group(self.closed(inner, false)?)));
            }
            return Ok(Atom::Node(self.capture(inner, None)?));
        }
        let Some(ch) = self.peek() else { return Err(Invalid) };
        let node = match ch {
            '#' => {
                let close = self.p[self.i..].iter().position(|&ch| ch == ')').ok_or(Invalid)?;
                self.i += close + 1;
                return Ok(Atom::Nothing);
            }
            '[' => {
                self.i += 1;
                Node::Set(Box::new(self.perl_class(opts)?))
            }
            ':' => {
                self.i += 1;
                kept_group(self.closed(inner, false)?)
            }
            '|' => {
                self.i += 1;
                kept_group(self.closed(inner, true)?)
            }
            '>' => {
                self.i += 1;
                Node::Atomic(Box::new(self.closed(inner, false)?))
            }
            '=' | '!' => {
                self.i += 1;
                self.assertion(inner, false, ch == '!', true)?
            }
            '*' => {
                self.i += 1;
                self.assertion(inner, false, false, false)?
            }
            '<' if matches!(self.peek_at(1), Some('=' | '!' | '*')) => {
                let kind = self.peek_at(1).expect("a kind");
                self.i += 2;
                self.assertion(inner, true, kind == '!', kind != '*')?
            }
            '<' | '\'' => {
                self.i += 1;
                let name = self.name(if ch == '<' { '>' } else { '\'' })?;
                self.capture(inner, Some(name))?
            }
            'P' => {
                self.i += 1;
                match self.peek() {
                    Some('<') => {
                        self.i += 1;
                        let name = self.name('>')?;
                        self.capture(inner, Some(name))?
                    }
                    Some('=') => {
                        self.i += 1;
                        let name = self.name(')')?;
                        Node::Backref { target: Target::Name(name), caseless: opts.caseless() }
                    }
                    Some('>') => {
                        self.i += 1;
                        let name = self.name(')')?;
                        Node::Call(Target::Name(name))
                    }
                    _ => return Err(Invalid),
                }
            }
            'R' if self.peek_at(1) == Some(')') => {
                self.i += 2;
                Node::Call(Target::Number(0))
            }
            '0'..='9' | '+' => {
                let group = self.group_number(true)?.ok_or(Invalid)?;
                if !self.eat(')') {
                    return Err(Invalid);
                }
                Node::Call(Target::Number(group))
            }
            '-' if self.peek_at(1).is_some_and(|d| d.is_ascii_digit()) => {
                let group = self.group_number(false)?.ok_or(Invalid)?;
                if !self.eat(')') {
                    return Err(Invalid);
                }
                Node::Call(Target::Number(group))
            }
            '&' => {
                self.i += 1;
                let name = self.name(')')?;
                Node::Call(Target::Name(name))
            }
            '(' => {
                self.i += 1;
                self.conditional(inner)?
            }
            // Excel's PCRE2 refuses callouts (PCRE2_EXTRA_NEVER_CALLOUT): "(?C)a", "(?C1)a" and
            // "(?C\"x\")a" are #VALUE!.
            'C' => return Err(Invalid),
            _ => return self.option_setting(opts),
        };
        Ok(Atom::Node(node))
    }

    /// `(?flags)` or `(?flags:...)`.
    fn option_setting(&mut self, opts: &mut Options) -> Parse<Atom> {
        let mut new = *opts;
        let mut unset = false;
        let mut more = false;
        // `(?^)` unsets i, m, n, r, s and x only (Excel: "(?U)(?^)a+" finds "a", "(?aD)(?^)\d"
        // does not match U+0660, "(?J)(?^)" still allows duplicate names).
        if self.eat('^') {
            new.caseless = false;
            new.multiline = false;
            new.no_auto_capture = false;
            new.restrict = false;
            new.dotall = false;
            new.extended = false;
            new.extended_more = false;
        }
        let caret = self.p[self.i - 1] == '^';
        loop {
            let Some(ch) = self.peek() else { return Err(Invalid) };
            self.i += 1;
            let on = !unset;
            match ch {
                'i' => new.caseless = on,
                'm' => new.multiline = on,
                'n' => new.no_auto_capture = on,
                'r' => new.restrict = on,
                's' => new.dotall = on,
                'x' => {
                    // `x` alone ends an earlier group's `xx` (Excel: "(?xx)(?x)[a b]" matches a space).
                    more |= on && self.eat('x');
                    new.extended_more = on && more;
                    new.extended = on;
                }
                'U' => new.ungreedy = on,
                'J' => new.dupnames = on,
                'a' => {
                    let mut any = false;
                    while let Some(kind) = self.peek() {
                        match kind {
                            'D' => new.ascii_digit = on,
                            'S' => new.ascii_space = on,
                            'W' => new.ascii_word = on,
                            'P' => new.ascii_posix = on,
                            'T' => new.ascii_posix_digit = on,
                            _ => break,
                        }
                        any = true;
                        self.i += 1;
                    }
                    // `(?a)` alone is every kind, and `(?-a)` unsets them all (Excel:
                    // "(?aT)(?-a)[[:digit:]]" matches U+0660).
                    if !any {
                        new.ascii_digit = on;
                        new.ascii_space = on;
                        new.ascii_word = on;
                        new.ascii_posix = on;
                        new.ascii_posix_digit = on;
                    }
                }
                '-' if !unset && !caret => unset = true,
                ')' => {
                    *opts = new;
                    return Ok(Atom::Option);
                }
                ':' => {
                    let body = self.closed(new, false)?;
                    return Ok(Atom::Node(kept_group(body)));
                }
                _ => return Err(Invalid),
            }
        }
    }

    /// `(*VERB)`, `(*VERB:NAME)` and the alphabetic assertions such as `(*pla:...)`.
    fn starred(&mut self, opts: Options) -> Parse<Atom> {
        let start = self.i;
        while self.peek().is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_') {
            self.i += 1;
        }
        let word: String = self.p[start..self.i].iter().collect();
        let assertion = match word.as_str() {
            "pla" | "positive_lookahead" => Some((false, false, true)),
            "nla" | "negative_lookahead" => Some((false, true, true)),
            "plb" | "positive_lookbehind" => Some((true, false, true)),
            "nlb" | "negative_lookbehind" => Some((true, true, true)),
            "napla" | "non_atomic_positive_lookahead" => Some((false, false, false)),
            "naplb" | "non_atomic_positive_lookbehind" => Some((true, false, false)),
            _ => None,
        };
        if let Some((behind, negate, atomic)) = assertion {
            if !self.eat(':') {
                return Err(Invalid);
            }
            return Ok(Atom::Node(self.assertion(opts, behind, negate, atomic)?));
        }
        match word.as_str() {
            "atomic" => {
                if !self.eat(':') {
                    return Err(Invalid);
                }
                return Ok(Atom::Node(Node::Atomic(Box::new(self.closed(opts, false)?))));
            }
            "sr" | "script_run" | "asr" | "atomic_script_run" => {
                if !self.eat(':') {
                    return Err(Invalid);
                }
                let atomic = word.starts_with('a');
                let body = self.closed(opts, false)?;
                return Ok(Atom::Node(Node::ScriptRun { atomic, body: Box::new(body) }));
            }
            "scs" | "scan_substring" => {
                if !self.eat(':') {
                    return Err(Invalid);
                }
                let groups = self.group_list()?;
                self.open.push(None);
                let body = self.closed(opts, false);
                self.open.pop();
                return Ok(Atom::Node(Node::Scan { groups, body: Box::new(body?) }));
            }
            _ => {}
        }
        let name = if self.eat(':') {
            let close = self.p[self.i..].iter().position(|&ch| ch == ')').ok_or(Invalid)?;
            let name: String = self.p[self.i..self.i + close].iter().collect();
            self.i += close;
            Some(name)
        } else {
            None
        };
        if !self.eat(')') {
            return Err(Invalid);
        }
        if name.as_deref() == Some("") {
            return Err(Invalid);
        }
        let (verb, name) = match (word.as_str(), name) {
            ("ACCEPT", name) => (Verb::Accept(self.open.iter().rev().map_while(|group| *group).collect()), name),
            ("FAIL" | "F", name) => (Verb::Fail, name),
            ("COMMIT", name) => (Verb::Commit, name),
            ("PRUNE", name) => (Verb::Prune, name),
            ("SKIP", None) => (Verb::Skip, None),
            ("SKIP", Some(name)) => (Verb::SkipTo(name), None),
            ("THEN", name) => (Verb::Then, name),
            ("MARK" | "", Some(name)) => (Verb::Mark(name), None),
            _ => return Err(Invalid),
        };
        Ok(Atom::Node(Node::Verb { verb, name }))
    }

    /// The test after `(?(VERSION`: `>=n.m)` or `=n.m)` against Excel's PCRE2, release 10.46
    /// (Excel: VERSION>=10.46 and VERSION=10.46 hold, VERSION>=10.47 and VERSION=10.45 do not).
    fn version(&mut self) -> Parse<bool> {
        let at_least = self.eat('>');
        if !self.eat('=') {
            return Err(Invalid);
        }
        let number = |parser: &mut Self, most: usize| -> Parse<u32> {
            let start = parser.i;
            while parser.peek().is_some_and(|d| d.is_ascii_digit()) && parser.i - start < most {
                parser.i += 1;
            }
            let text: String = parser.p[start..parser.i].iter().collect();
            text.parse().map_err(|_| Invalid)
        };
        let major = number(self, 9)?;
        let minor = if self.eat('.') {
            let start = self.i;
            let minor = number(self, 2)?;
            if self.i - start == 1 { minor * 10 } else { minor }
        } else {
            0
        };
        if !self.eat(')') {
            return Err(Invalid);
        }
        let version = (major, minor);
        Ok(if at_least { (10, 46) >= version } else { (10, 46) == version })
    }

    /// The groups a substring scan reads: `(1)`, `(1,2)`, `(-1)`, `(<name>)` or `('name')`.
    fn group_list(&mut self) -> Parse<Vec<Target>> {
        if !self.eat('(') {
            return Err(Invalid);
        }
        let mut groups = Vec::new();
        loop {
            let target = if let Some(group) = self.group_number(true)? {
                if group == 0 {
                    return Err(Invalid);
                }
                Target::Number(group)
            } else if self.eat('<') {
                Target::Name(self.name('>')?)
            } else if self.eat('\'') {
                Target::Name(self.name('\'')?)
            } else {
                return Err(Invalid);
            };
            groups.push(target);
            if self.eat(')') {
                return Ok(groups);
            }
            if !self.eat(',') {
                return Err(Invalid);
            }
        }
    }

    /// A conditional group after its `(?(`.
    fn conditional(&mut self, opts: Options) -> Parse<Node> {
        let cond = if self.rest_starts("?=") || self.rest_starts("?!") || self.rest_starts("?<=") || self.rest_starts("?<!") {
            self.i += 1;
            let behind = self.eat('<');
            let negate = self.peek() == Some('!');
            self.i += 1;
            let Node::Look { body, .. } = self.assertion(opts, behind, negate, true)? else { unreachable!() };
            Cond::Assert { behind, negate, body }
        } else if self.rest_starts("*") {
            self.i += 1;
            match self.starred(opts)? {
                Atom::Node(Node::Look { behind, negate, atomic: true, body }) => Cond::Assert { behind, negate, body },
                // A non-atomic assertion is no condition (Excel: "(?(*napla:a)ab|c)" is #VALUE!).
                Atom::Node(Node::Look { .. }) => return Err(Invalid),
                _ => return Err(Invalid),
            }
        } else if self.rest_starts("?C") {
            // A callout as a condition: Excel's PCRE2 refuses callouts.
            return Err(Invalid);
        } else if let Some(group) = self.group_number(true)? {
            if group == 0 || !self.eat(')') {
                return Err(Invalid);
            }
            Cond::Group(Target::Number(group))
        } else if self.eat('<') {
            let name = self.name('>')?;
            if !self.eat(')') {
                return Err(Invalid);
            }
            Cond::Group(Target::Name(name))
        } else if self.eat('\'') {
            let name = self.name('\'')?;
            if !self.eat(')') {
                return Err(Invalid);
            }
            Cond::Group(Target::Name(name))
        } else if self.eat_str("R)") {
            Cond::Recursion(None)
        } else if self.eat_str("R&") {
            let name = self.name(')')?;
            Cond::Recursion(Some(Target::Name(name)))
        } else if self.peek() == Some('R') && self.peek_at(1).is_some_and(|d| d.is_ascii_digit()) {
            self.i += 1;
            let group = self.group_number(false)?.ok_or(Invalid)?;
            if !self.eat(')') {
                return Err(Invalid);
            }
            Cond::Recursion(Some(Target::Number(group)))
        } else if self.eat_str("DEFINE)") {
            Cond::Define
        } else if self.eat_str("VERSION") {
            Cond::Version(self.version()?)
        } else {
            let name = self.name(')')?;
            Cond::Group(Target::Name(name))
        };
        let body = self.closed(opts, false)?;
        let (yes, no) = match body {
            Node::Alt(mut branches) => {
                if branches.len() > 2 || matches!(cond, Cond::Define) {
                    return Err(Invalid);
                }
                let no = branches.pop().expect("two");
                (branches.pop().expect("two"), no)
            }
            body => (body, Node::Empty),
        };
        Ok(Node::Cond { cond, yes: Box::new(yes), no: Box::new(no) })
    }
}

/// A non-capturing group, as a sequence of one piece: the compiled-size reckoning counts its
/// brackets ([`super::size`]) and the matcher PCRE2's frames for it ([`super::compile`]).
fn kept_group(body: Node) -> Node {
    Node::Seq(vec![body])
}

/// A class of one character, or of one character and its single other case, which PCRE2 compiles
/// as that character: it then counts as the first character of a match (Excel: "(*COMMIT)[a]bc"
/// and "(*COMMIT)[aA]bc" find "abc" in "xyzabc", "(*COMMIT)[ab]bc" nothing).
fn one_character(set: &Set) -> Option<Node> {
    let [items] = set.operands.as_slice() else { return None };
    if set.negated || set.op != SetOp::Union {
        return None;
    }
    // Each listed character counts, a repeated one too (Excel: REPT("[aa]",5000) is too large).
    let mut chars: Vec<char> = Vec::new();
    for item in items {
        match *item {
            Item::Char(ch) => chars.push(ch),
            _ => return None,
        }
    }
    match chars.as_slice() {
        [ch] => Some(Node::Char { ch: *ch, caseless: set.caseless }),
        [a, b] if !set.caseless.on && a != b => {
            let mut forms: Vec<char> = unicode::caseless_set(*a, false).collect();
            forms.sort_unstable();
            let mut pair = vec![*a, *b];
            pair.sort_unstable();
            (forms == pair).then(|| Node::Char { ch: *a, caseless: Caseless { on: true, restrict: false, turkish: false } })
        }
        _ => None,
    }
}

/// The value of three octal digits at the start of `p`, if they are there.
fn octal_triple(p: &[char]) -> Option<u32> {
    let digits: Vec<u32> = p.iter().take(3).map_while(|ch| ch.to_digit(8)).collect();
    (digits.len() == 3).then(|| digits.iter().fold(0, |value, d| value * 8 + d))
}

/// PCRE2's white space in extended mode: the Unicode Pattern_White_Space characters.
fn is_pattern_space(ch: char) -> bool {
    matches!(ch, '\t'..='\r' | ' ' | '\u{85}' | '\u{200e}' | '\u{200f}' | '\u{2028}' | '\u{2029}')
}

/// The class a `\p` property names. Names are matched loosely (case, spaces, hyphens and
/// underscores aside). Excel 16.0.20625 (PCRE2 10.46): the general categories by their one- and
/// two-letter names and `L&` or `LC` (`\p{Letter}` and `\p{gc=Ll}` are #VALUE!); scripts by long or
/// four-letter name, with `sc:`, `scx:`, `Script=` or `Script_Extensions=` before them; binary
/// properties by name or alias, without a value; bidi classes as `bc:` or `Bidi_Class=` and the
/// short value (`\p{bc=Left_To_Right}` is #VALUE!); `Any` and PCRE2's `Xan`, `Xps`, `Xsp`, `Xwd`
/// and `Xuc`. Under caseless matching `\p{Lu}`, `\p{Ll}` and `\p{Lt}` match any cased letter
/// ("a" matches `(?i)\p{Lu}`, U+01C5 matches it too).
pub(super) fn property_class(text: &str, caseless: bool) -> Parse<Class> {
    let (key, value) = match text.find([':', '=']) {
        Some(at) => (Some(unicode::loose(&text[..at])), unicode::loose(&text[at + 1..])),
        None => (None, unicode::loose(text)),
    };
    if let Some(key) = key {
        return match unicode::property_name(&key) {
            Some("Script") => unicode::script_index(&value).map(Class::Script).ok_or(Invalid),
            Some("Script_Extensions") => unicode::script_index(&value).map(Class::ScriptExtension).ok_or(Invalid),
            Some("Bidi_Class") => short_bidi(&value).map(Class::Bidi).ok_or(Invalid),
            _ => Err(Invalid),
        };
    }
    let cased = || unicode::category_mask("Lu") | unicode::category_mask("Ll") | unicode::category_mask("Lt");
    Ok(match value.as_str() {
        "any" => Class::Any,
        "l&" | "lc" => Class::Categories(cased()),
        "lu" | "ll" | "lt" if caseless => Class::Categories(cased()),
        "xan" => Class::Alnum,
        "xps" | "xsp" => Class::Space { ascii: false },
        "xwd" => Class::Word { ascii: false },
        "xuc" => Class::UniversalName,
        _ => {
            if let Some(mask) = short_category(&value) {
                return Ok(Class::Categories(mask));
            }
            if let Some(script) = unicode::script_index(&value) {
                return Ok(Class::ScriptExtension(script));
            }
            if let Some(index) = unicode::property_name(&value).and_then(unicode::binary_index) {
                return Ok(Class::Binary(index));
            }
            if value == "ascii" {
                return Ok(Class::Ascii(AsciiClass::Ascii));
            }
            return Err(Invalid);
        }
    })
}

/// A general category by its one- or two-letter name: the mask of the categories it covers.
fn short_category(loose: &str) -> Option<u32> {
    let mut chars = loose.chars();
    let first = chars.next()?.to_ascii_uppercase();
    let name: String = std::iter::once(first).chain(chars).collect();
    let known = super::tables::GC_NAMES.iter().any(|gc| *gc == name || (name.len() == 1 && gc.starts_with(&name)));
    (known && name.len() <= 2).then(|| unicode::category_mask(&name))
}

/// A bidi class by its short name.
fn short_bidi(loose: &str) -> Option<u8> {
    super::tables::BIDI_NAMES.iter().position(|name| name.eq_ignore_ascii_case(loose)).map(|at| at as u8)
}

/// Resolve names in references, check numbered references and return the group names.
fn resolve(node: &mut Node, names: &[(String, usize)], groups: usize) -> Parse<()> {
    let lookup = |target: &mut Target, allow_zero: bool| -> Parse<()> {
        let found = match target {
            Target::Number(n) => {
                if *n > groups || (*n == 0 && !allow_zero) {
                    return Err(Invalid);
                }
                vec![*n]
            }
            Target::Name(name) => {
                let found: Vec<usize> = names.iter().filter(|(known, _)| known == name).map(|&(_, n)| n).collect();
                if found.is_empty() {
                    return Err(Invalid);
                }
                found
            }
            Target::Groups(_) => return Ok(()),
        };
        *target = Target::Groups(found);
        Ok(())
    };
    match node {
        Node::Backref { target, .. } => lookup(target, false)?,
        Node::Call(target) => lookup(target, true)?,
        Node::Seq(items) | Node::Alt(items) => {
            for item in items {
                resolve(item, names, groups)?;
            }
        }
        Node::Capture { body, .. } | Node::Atomic(body) | Node::Repeat { body, .. } | Node::Look { body, .. } | Node::ScriptRun { body, .. } => {
            resolve(body, names, groups)?
        }
        Node::Scan { groups: targets, body } => {
            for target in targets.iter_mut() {
                lookup(target, false)?;
            }
            resolve(body, names, groups)?;
        }
        Node::Cond { cond, yes, no } => {
            match cond {
                Cond::Group(target) => lookup(target, false)?,
                // (?(R0)...) asks whether the innermost call is of the whole pattern (Excel:
                // REGEXEXTRACT("aba","(?(R0)b|a(?R)a)") is "aba").
                Cond::Recursion(Some(target)) => lookup(target, true)?,
                Cond::Assert { body, .. } => resolve(body, names, groups)?,
                Cond::Recursion(None) | Cond::Define | Cond::Version(_) => {}
            }
            resolve(yes, names, groups)?;
            resolve(no, names, groups)?;
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn parse(pattern: &[char], caseless: bool) -> Parse<Parsed> {
    let mut parser = Parser {
        p: pattern,
        i: 0,
        groups: 0,
        in_lookbehind: false,
        behind_branches: 0,
        names: Vec::new(),
        settings: Settings {
            newline: Newline::AnyCrLf,
            bsr_anycrlf: false,
            not_empty: false,
            not_empty_at_start: false,
            no_start_optimize: false,
            no_auto_possess: false,
            no_dotstar_anchor: false,
            restrict: false,
            turkish: false,
            heap_limit: None,
            match_limit: None,
            depth_limit: None,
        },
        open: Vec::new(),
        depth: 0,
        joins: 0,
        rounds: 0,
    };
    parser.start_settings()?;
    let opts = Options { caseless, restrict: parser.settings.restrict, turkish: parser.settings.turkish, ..Options::default() };
    let mut root = parser.alternation(opts, false)?;
    if parser.i < pattern.len() {
        // A `)` with no `(` does not compile.
        return Err(Invalid);
    }
    let groups = parser.groups;
    resolve(&mut root, &parser.names, groups)?;
    let mut group_names = vec![None; groups];
    for (name, number) in &parser.names {
        group_names[number - 1].get_or_insert_with(|| name.clone());
    }
    Ok(Parsed { root, groups, group_names, settings: parser.settings })
}
