//! The text of shapes in parts (dc-3zb90): `TextRange2.Characters`, `Paragraphs` and `Runs` with the fonts and paragraphs of
//! a part, and `TextFrame.Characters(Start, Length)`. What the text states is a list of runs for each paragraph
//! ([`calc_doc_model::ShapeBody::runs`]); here it is taken apart into letters, changed and put together again.
use super::drawing_facts::{tri, truth};
use super::chart_parts::one;
use super::report::{report, text_arg};
use super::report_draw::number;
use super::*;
use crate::{ShapeChange, WorkbookCommand};
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{ParagraphLook, Shape, ShapeBody, ShapeKind, ShapeTextRun, TextSpace};
use calc_object_model::{ReportItem, TextPart, TextUnit};
use std::ops::Range;

const SHAPES: &str = "dc-3zb90";
const EMU: f64 = 12_700.0;
/// What a member of the newer font or paragraph says that differs between the parts of a text: `msoUndefined`, and
/// for a length the smallest Long.
const MIXED: i32 = -2;
const MIXED_LENGTH: i32 = i32::MIN;
/// How far one level of a list is from the next, in EMU.
const LEVEL: i64 = 457_200;

/// `MsoTextUnderlineType` and `ST_TextUnderlineType`, by number.
const UNDERLINES: [&str; 18] = [
    "none", "words", "sng", "dbl", "heavy", "dotted", "dottedHeavy", "dash", "dashHeavy", "dashLong", "dashLongHeavy", "dotDash",
    "dotDashHeavy", "dotDotDash", "dotDotDashHeavy", "wavy", "wavyHeavy", "wavyDbl",
];
const STRIKES: [&str; 3] = ["noStrike", "sngStrike", "dblStrike"];
const CAPS: [&str; 3] = ["none", "small", "all"];
/// `MsoBaselineAlignment` and `ST_TextFontAlignType`, from 1.
const ON_LINE: [&str; 5] = ["base", "t", "ctr", "b", "auto"];

fn bad() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

fn failed() -> AutoError {
    AutoError::excel(440, "Automation error")
}

fn no_such_part() -> AutoError {
    AutoError::excel(-2147024809, "The index into the specified collection is out of bounds.")
}

/// The number a list gives the name, 0 for one it doesn't have.
fn place_in(list: &[&str], name: Option<&str>) -> i32 {
    name.and_then(|name| list.iter().position(|held| *held == name)).unwrap_or(0) as i32
}

fn named(list: &[&str], number: i64) -> Result<String, AutoError> {
    usize::try_from(number).ok().and_then(|at| list.get(at)).map(|name| (*name).to_owned()).ok_or_else(bad)
}

/// One letter with its font, or the end of a paragraph.
#[derive(Clone, Copy, PartialEq)]
enum Letter {
    Of(char, usize),
    End,
}

impl Letter {
    fn units(self) -> usize {
        match self {
            Letter::Of(letter, _) => letter.len_utf16(),
            Letter::End => 1,
        }
    }
}

/// A shape's text as letters.
pub(super) struct Letters {
    letters: Vec<Letter>,
    fonts: Vec<ShapeTextRun>,
    alignment: Vec<Option<String>>,
    looks: Vec<ParagraphLook>,
}

impl Letters {
    pub(super) fn of(text: &[String], body: &ShapeBody) -> Letters {
        // The first font is the whole text's, which an empty text keeps.
        let mut held = Letters { letters: Vec::new(), fonts: vec![body.run_of("")], alignment: body.alignment.clone(), looks: body.paragraphs.clone() };
        for (index, runs) in body.all_runs(text).into_iter().enumerate() {
            if index > 0 {
                held.letters.push(Letter::End);
            }
            for run in runs {
                let letters: Vec<char> = run.text.chars().collect();
                held.fonts.push(ShapeTextRun { text: String::new(), ..run });
                let font = held.fonts.len() - 1;
                held.letters.extend(letters.into_iter().map(|letter| Letter::Of(letter, font)));
            }
        }
        let count = held.paragraphs().len();
        held.alignment.resize(count, None);
        held.looks.resize(count, ParagraphLook::default());
        held
    }

    /// The letters that UTF-16 units `part` stands for. One that it holds in part is there whole (Excel 16.0.20729).
    fn place(&self, part: Option<TextPart>) -> Range<usize> {
        let Some(part) = part else { return 0..self.letters.len() };
        let at = |units: usize| {
            let mut before = 0;
            self.letters.iter().position(|letter| {
                let here = before >= units;
                before += letter.units();
                here
            }).unwrap_or(self.letters.len())
        };
        let (start, end) = (at(part.start as usize), at(part.start as usize + part.length as usize));
        let within = part.length > 0 && start > 0 && {
            let before: usize = self.letters[..start].iter().map(|letter| letter.units()).sum();
            before > part.start as usize
        };
        start - usize::from(within)..end
    }

    fn text(&self, place: Range<usize>) -> String {
        self.letters[place].iter().map(|letter| match letter {
            Letter::Of(letter, _) => *letter,
            Letter::End => '\n',
        }).collect()
    }

    /// Each paragraph's letters, without its end.
    fn paragraphs(&self) -> Vec<Range<usize>> {
        let mut from = 0;
        let mut out = Vec::new();
        for (at, letter) in self.letters.iter().enumerate() {
            if *letter == Letter::End {
                out.push(from..at);
                from = at + 1;
            }
        }
        out.push(from..self.letters.len());
        out
    }

    /// The paragraphs that `place` reaches into.
    fn paragraphs_at(&self, place: &Range<usize>) -> Range<usize> {
        let ends = |to: usize| self.letters[..to].iter().filter(|letter| **letter == Letter::End).count();
        // The end of a paragraph belongs to it.
        ends(place.start)..ends(place.end.max(place.start + 1).min(self.letters.len() + 1).saturating_sub(1)) + 1
    }

    /// Stretches of one font, which reach over the ends of paragraphs.
    fn runs(&self, place: Range<usize>) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = Vec::new();
        let mut open: Option<usize> = None;
        for at in place {
            let font = if let Letter::Of(_, font) = self.letters[at] { Some(font) } else { None };
            let same = match (open, font) {
                (Some(held), Some(font)) => self.fonts[held].same_style_as(&self.fonts[font]),
                _ => true,
            };
            match out.last_mut() {
                Some(run) if same => run.end = at + 1,
                _ => out.push(at..at + 1),
            }
            open = font.or(open);
        }
        out
    }

    /// The fonts of the letters at `place`; of the letter beside it where there is none.
    fn fonts_at(&self, place: Range<usize>) -> Vec<&ShapeTextRun> {
        let mut found: Vec<usize> = self.letters[place.clone()].iter().filter_map(|letter| match letter {
            Letter::Of(_, font) => Some(*font),
            Letter::End => None,
        }).collect();
        found.dedup();
        if found.is_empty() {
            found.push(self.font_beside(place.start));
        }
        found.into_iter().map(|font| &self.fonts[font]).collect()
    }

    fn font_beside(&self, at: usize) -> usize {
        let font = |letter: &Letter| if let Letter::Of(_, font) = letter { Some(*font) } else { None };
        self.letters[..at].iter().rev().find_map(font).or_else(|| self.letters[at..].iter().find_map(font)).unwrap_or(0)
    }

    fn change_fonts(&mut self, place: Range<usize>, change: impl Fn(&mut ShapeTextRun) -> Result<(), AutoError>) -> Result<(), AutoError> {
        if self.letters.iter().all(|letter| *letter == Letter::End) {
            return change(&mut self.fonts[0]);
        }
        let mut changed: Vec<Option<usize>> = vec![None; self.fonts.len()];
        for at in place {
            let Letter::Of(letter, font) = self.letters[at] else { continue };
            let new = match changed[font] {
                Some(new) => new,
                None => {
                    let mut own = self.fonts[font].clone();
                    change(&mut own)?;
                    self.fonts.push(own);
                    changed[font] = Some(self.fonts.len() - 1);
                    self.fonts.len() - 1
                }
            };
            self.letters[at] = Letter::Of(letter, new);
        }
        Ok(())
    }

    /// Put `text` in the place of the letters there, in the font of the first of them, or of the one before. A line feed
    /// stays in its paragraph (Excel 16.0.20729).
    fn replace(&mut self, place: Range<usize>, text: &str) -> Range<usize> {
        let font = match self.letters.get(place.start) {
            Some(Letter::Of(_, font)) if !place.is_empty() => *font,
            _ => self.font_beside(place.start),
        };
        let first = self.letters[..place.start].iter().filter(|letter| **letter == Letter::End).count();
        let gone = self.letters[place.clone()].iter().filter(|letter| **letter == Letter::End).count();
        let new: Vec<Letter> = text.replace("\r\n", "\r").chars().map(|letter| match letter {
            '\r' => Letter::End,
            letter => Letter::Of(letter, font),
        }).collect();
        let come = new.iter().filter(|letter| **letter == Letter::End).count();
        // Paragraphs that come look like the one they come from.
        let (align, look) = (self.alignment[first].clone(), self.looks[first].clone());
        self.alignment.splice(first + 1..first + 1 + gone, vec![align; come]);
        self.looks.splice(first + 1..first + 1 + gone, vec![look; come]);
        let end = place.start + new.len();
        let start = place.start;
        self.letters.splice(place, new);
        start..end
    }

    /// Where `place` is in UTF-16 units.
    fn part(&self, place: Range<usize>, unit: TextUnit) -> TextPart {
        let units = |letters: &[Letter]| letters.iter().map(|letter| letter.units()).sum::<usize>() as u32;
        TextPart { start: units(&self.letters[..place.start]), length: units(&self.letters[place]), unit }
    }

    /// The paragraphs' texts, and `body` with their fonts and looks.
    fn into_body(mut self, body: &mut ShapeBody) -> Vec<String> {
        let paragraphs = self.paragraphs();
        let mut runs = Vec::new();
        for place in &paragraphs {
            let mut own: Vec<ShapeTextRun> = Vec::new();
            let mut open = None;
            for letter in &self.letters[place.clone()] {
                let Letter::Of(letter, font) = *letter else { continue };
                if open != Some(font) {
                    own.push(self.fonts[font].clone());
                    open = Some(font);
                }
                own.last_mut().expect("a run is open").text.push(letter);
            }
            runs.push(own);
        }
        if runs.iter().all(Vec::is_empty) {
            body.take_font(&self.fonts[0]);
            body.runs.clear();
        } else {
            body.set_runs(runs);
        }
        body.alignment = std::mem::take(&mut self.alignment);
        body.paragraphs = std::mem::take(&mut self.looks);
        if body.paragraphs.iter().all(|look| *look == ParagraphLook::default()) {
            body.paragraphs.clear();
        }
        paragraphs.into_iter().map(|place| self.text(place)).collect()
    }
}

/// What all have in common; `None` where they differ.
fn common<T: PartialEq>(mut all: impl Iterator<Item = T>) -> Option<T> {
    let first = all.next()?;
    all.all(|other| other == first).then_some(first)
}

fn whole_number(value: Option<i32>) -> AutoValue {
    AutoValue::I4(value.unwrap_or(MIXED))
}

fn single(value: Option<f64>) -> AutoValue {
    AutoValue::R4(value.unwrap_or(f64::from(MIXED_LENGTH)) as f32)
}

impl WorkbookAutomation {
    /// The part of a shape's text that `target` is; `None` for all of it.
    pub(super) fn part_of_text(target: &ObjectRef) -> Option<TextPart> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::ShapeTextPart(_, part), .. } => Some(*part),
            ObjectKey::Report { item: ReportItem::ShapeTextColour(_, part), .. } => *part,
            _ => None,
        }
    }

    fn text_shape(target: &ObjectRef) -> Result<u32, AutoError> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::ShapeTextColour(id, _), .. } => Ok(*id),
            _ => Self::shape_only(target),
        }
    }

    /// Reads the letters of the shape's text as it shows.
    fn letters<T>(&self, target: &ObjectRef, read: impl Fn(&Letters, Range<usize>) -> Result<T, AutoError>) -> Result<T, AutoError> {
        let (id, part) = (Self::text_shape(target)?, Self::part_of_text(target));
        self.read_host(target, |session, sheet, _| {
            let shape = Self::shape_of(session, sheet, id)?;
            let shown = session.host().shown_shape(sheet, &shape);
            let letters = Letters::of(shown.text.as_deref().unwrap_or_default(), &shape.body);
            let place = letters.place(part);
            read(&letters, place)
        })
    }

    /// The fonts of the letters that `target` stands for.
    pub(super) fn text_fonts(&self, target: &ObjectRef) -> Result<Vec<ShapeTextRun>, AutoError> {
        self.letters(target, |letters, place| Ok(letters.fonts_at(place).into_iter().cloned().collect()))
    }

    fn change_letters(
        &self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut Letters, Range<usize>) -> Result<(), AutoError>,
    ) -> Reply {
        let (id, part) = (Self::text_shape(target)?, Self::part_of_text(target));
        let (_, sheet, _) = Self::report_key(target)?;
        self.command(call, |session| {
            let shape = Self::shape_of(session, sheet, id)?;
            Self::holds_text(&shape)?;
            let mut body = shape.body.clone();
            let text = shape.text.clone().unwrap_or_default();
            if body.other_parts {
                return Err(AutoError::not_modelled(format!("{} of a text with line breaks or fields in it", call.label()), SHAPES));
            }
            let mut letters = Letters::of(&text, &body);
            let place = letters.place(part);
            change(&mut letters, place)?;
            let paragraphs = letters.into_body(&mut body);
            let same = paragraphs == text || text.is_empty() && paragraphs.iter().all(String::is_empty);
            let body = Box::new(body);
            let change = if same { ShapeChange::Body { id, body } } else { ShapeChange::TextParts { id, paragraphs, body } };
            Ok(WorkbookCommand::Shape { sheet, revision: session.host().revision().get(), change })
        })
    }

    pub(super) fn holds_text(shape: &Shape) -> Result<(), AutoError> {
        match shape.kind {
            ShapeKind::Shape | ShapeKind::TextBox => Ok(()),
            _ => Err(AutoError::excel(-2147024809, "The specified value is out of range.")),
        }
    }

    /// Change the font of the letters that `target` stands for; the rest of what each states stays.
    pub(super) fn change_fonts(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut ShapeTextRun) -> Result<(), AutoError>) -> Reply {
        let id = Self::text_shape(target)?;
        let whole = Self::part_of_text(target).is_none();
        let other = self.read_host(target, |session, sheet, _| Ok(Self::shape_of(session, sheet, id)?.body.other_parts))?;
        if other && whole {
            // A text with things in it that the model doesn't keep has one font to change, that of all of it.
            let (_, sheet, _) = Self::report_key(target)?;
            return self.command(call, |session| {
                let shape = Self::shape_of(session, sheet, id)?;
                Self::holds_text(&shape)?;
                let mut body = shape.body;
                let mut run = body.run_of("");
                change(&mut run)?;
                body.take_font(&run);
                Ok(WorkbookCommand::Shape { sheet, revision: session.host().revision().get(), change: ShapeChange::Body { id, body: Box::new(body) } })
            });
        }
        self.change_letters(target, call, |letters, place| letters.change_fonts(place, &change))
    }

    /// Change what the paragraphs state that `target` reaches into.
    fn change_paragraphs(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut Option<String>, &mut ParagraphLook) -> Result<(), AutoError>) -> Reply {
        let part = Self::part_of_text(target);
        self.change_body(target, call, |shape, body| {
            let text = shape.text.clone().unwrap_or_default();
            let letters = Letters::of(&text, body);
            let (mut alignment, mut looks) = (letters.alignment.clone(), letters.looks.clone());
            for at in letters.paragraphs_at(&letters.place(part)) {
                change(&mut alignment[at], &mut looks[at])?;
            }
            let plain = looks.iter().all(|look| *look == ParagraphLook::default());
            (body.alignment, body.paragraphs) = (alignment, if plain { Vec::new() } else { looks });
            Ok(())
        })
    }

    fn paragraphs_read<T>(&self, target: &ObjectRef, read: impl Fn(&[(Option<&str>, &ParagraphLook)]) -> T) -> Result<T, AutoError> {
        self.letters(target, |letters, place| {
            let all: Vec<_> = letters.paragraphs_at(&place).map(|at| (letters.alignment[at].as_deref(), &letters.looks[at])).collect();
            Ok(read(&all))
        })
    }

    /// The object for a part of the text of the shape that `target` belongs to.
    fn text_part(target: &ObjectRef, class: &str, part: TextPart) -> Reply {
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(workbook, sheet, class, ReportItem::ShapeTextPart(Self::text_shape(target)?, part)))
    }

    /// `Characters(Start, Length)` of the older frame: to the end where it says no length, or none. Letters behind the
    /// last one are refused, and the place for more text behind it is not (Excel 16.0.20729).
    pub(super) fn older_characters(&self, target: &ObjectRef, start: Option<i64>, length: Option<i64>) -> Reply {
        let part = self.letters(target, |letters, place| {
            let all = letters.part(place, TextUnit::Characters);
            let from = (start.unwrap_or(1) - 1).max(0);
            if from > i64::from(all.length) || from > 0 && from == i64::from(all.length) && length.is_some_and(|length| length > 0) {
                return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
            }
            let from = from as u32;
            let length = length.filter(|length| *length != 0).map_or(all.length - from, |length| length.clamp(0, i64::from(all.length - from)) as u32);
            Ok(TextPart { start: from, length, unit: TextUnit::Characters })
        })?;
        Self::text_part(target, "Characters", part)
    }

    /// `Characters`, `Paragraphs` and `Runs`: a range over that many of them from `Start`, or over all.
    fn units(&self, target: &ObjectRef, call: &Call<'_>, unit: TextUnit) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let place = |index: usize| if call.arg(index).is_missing() { Ok(None) } else { geometry::integer(call.arg(index)).map(Some) };
        // -1 is as good as nothing.
        let (start, count) = (place(0)?.filter(|start| *start != -1), place(1)?.filter(|count| *count != -1));
        let part = self.letters(target, |letters, place| {
            let units = letters.units_at(unit, place.clone());
            // One where only the first is named, and all where nothing is.
            let from = usize::try_from(start.unwrap_or(1) - 1).map_err(|_| no_such_part())?;
            let count = match count {
                Some(count) => usize::try_from(count).map_err(|_| no_such_part())?,
                None if start.is_some() => 1,
                None => units.len(),
            };
            let chosen = units.get(from..from.saturating_add(count)).ok_or_else(no_such_part)?;
            let found = match (chosen.first(), chosen.last()) {
                (Some(first), Some(last)) => first.start..last.end,
                _ => {
                    // Nothing, before the one it would begin with.
                    let at = units.get(from).map_or(place.end, |unit| unit.start);
                    at..at
                }
            };
            Ok(letters.part(found, unit))
        })?;
        Self::text_part(target, "TextRange2", part)
    }

    /// The text of a part, by macro; `None` for the whole text, which has a member of its own.
    pub(super) fn part_text(&self, target: &ObjectRef) -> Option<Reply> {
        Self::part_of_text(target)?;
        Some(self.letters(target, |letters, place| Ok(AutoValue::text(&letters.text(place)))))
    }

    /// Put `text` in the place of the part.
    pub(super) fn put_part_text(&self, target: &ObjectRef, call: &Call<'_>, text: &str) -> Reply {
        self.change_letters(target, call, |letters, place| {
            letters.replace(place, text);
            Ok(())
        })
    }

    /// `InsertAfter` and `InsertBefore`: the range of the new text, which counts as the one before did.
    fn insert_text(&self, target: &ObjectRef, call: &Call<'_>, after: bool) -> Reply {
        let text = if call.arg(0).is_missing() { String::new() } else { text_arg(call.arg(0))? };
        let at = |place: &Range<usize>| if after { place.end } else { place.start };
        let start = self.letters(target, |letters, place| Ok(letters.part(at(&place)..at(&place), TextUnit::Whole).start))?;
        self.change_letters(target, call, |letters, place| {
            letters.replace(at(&place)..at(&place), &text);
            Ok(())
        })?;
        let length = text.replace("\r\n", "\r").encode_utf16().count() as u32;
        let unit = Self::part_of_text(target).map_or(TextUnit::Whole, |part| part.unit);
        Self::text_part(target, "TextRange2", TextPart { start, length, unit })
    }

    pub(super) fn register_shape_text(handlers: &mut Handlers<Self>) {
        let mut on = |class: &str, member: &str, kind, body: calc_object_model::Handler<Self>| {
            handlers.on(class, member, kind, body);
        };
        on("TextRange2", "Characters", Get, |m, t, c| m.units(t, c, TextUnit::Characters));
        on("TextRange2", "Paragraphs", Get, |m, t, c| m.units(t, c, TextUnit::Paragraphs));
        on("TextRange2", "Runs", Get, |m, t, c| m.units(t, c, TextUnit::Runs));
        on("TextRange2", "Item", Method, |m, t, c| {
            let index = geometry::integer(one(c)?)?;
            let unit = Self::part_of_text(t).map_or(TextUnit::Whole, |part| part.unit);
            let part = m.letters(t, |letters, place| {
                let units = letters.units_at(unit, place);
                let found = usize::try_from(index - 1).ok().and_then(|at| units.get(at)).ok_or_else(no_such_part)?;
                Ok(letters.part(found.clone(), unit))
            })?;
            Self::text_part(t, "TextRange2", part)
        });
        on("TextRange2", "Count", Get, |m, t, c| {
            no_args(c)?;
            let unit = Self::part_of_text(t).map_or(TextUnit::Whole, |part| part.unit);
            m.letters(t, |letters, place| Ok(AutoValue::I4(letters.units_at(unit, place).len() as i32)))
        });
        for member in ["Length", "Start"] {
            on("TextRange2", member, Get, |m, t, c| {
                no_args(c)?;
                let part = m.letters(t, |letters, place| Ok(letters.part(place, TextUnit::Whole)))?;
                Ok(AutoValue::I4(if c.member.name == "Length" { part.length as i32 } else { part.start as i32 + 1 }))
            });
        }
        on("TextRange2", "InsertAfter", Method, |m, t, c| m.insert_text(t, c, true));
        on("TextRange2", "InsertBefore", Method, |m, t, c| m.insert_text(t, c, false));
        on("TextRange2", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.put_part_text(t, c, "")
        });
        on("TextRange2", "TrimText", Method, |m, t, c| {
            no_args(c)?;
            let part = m.letters(t, |letters, place| {
                let text = letters.text(place.clone());
                let before = text.chars().take_while(|letter| letter.is_whitespace()).count();
                let after = text.chars().rev().take_while(|letter| letter.is_whitespace()).count();
                let from = place.start + before;
                Ok(letters.part(from..(place.end - after).max(from), TextUnit::Whole))
            })?;
            Self::text_part(t, "TextRange2", part)
        });

        // Font2.
        for member in ["Strike", "Caps", "BaselineOffset", "Kerning", "Spacing", "Allcaps", "Smallcaps", "DoubleStrikeThrough", "StrikeThrough",
            "Subscript", "Superscript", "NameAscii", "NameComplexScript", "NameFarEast", "NameOther"] {
            on("Font2", member, Get, Self::drawing_font_get);
            on("Font2", member, Put, Self::drawing_font_put);
        }

        // ParagraphFormat2.
        on("ParagraphFormat2", "Alignment", Get, |m, t, c| {
            no_args(c)?;
            m.paragraphs_read(t, |all| whole_number(common(all.iter().map(|(align, _)| match align {
                Some("ctr") => 2,
                Some("r") => 3,
                Some("just") => 4,
                Some("dist") => 5,
                Some("thaiDist") => 6,
                Some("justLow") => 7,
                _ => 1,
            }))))
        });
        on("ParagraphFormat2", "Alignment", Put, |m, t, c| {
            let align = match geometry::integer(one(c)?)? { 1 => "l", 2 => "ctr", 3 => "r", 4 => "just", 5 => "dist", 6 => "thaiDist", 7 => "justLow", _ => return Err(bad()) };
            m.change_paragraphs(t, c, |held, _| {
                *held = Some(align.to_owned());
                Ok(())
            })
        });
        for member in ["LeftIndent", "RightIndent", "FirstLineIndent"] {
            on("ParagraphFormat2", member, Get, |m, t, c| {
                no_args(c)?;
                m.paragraphs_read(t, |all| single(common(all.iter().map(|(_, look)| {
                    let mut look = (*look).clone();
                    indent(&mut look, &c.member.name).unwrap_or(0) as f64 / EMU
                }))))
            });
            on("ParagraphFormat2", member, Put, |m, t, c| {
                let points = number(one(c)?)?;
                let least = if c.member.name == "FirstLineIndent" { -4032.0 } else { 0.0 };
                if !(least..=4032.0).contains(&points) {
                    return Err(bad());
                }
                m.change_paragraphs(t, c, |_, look| {
                    *indent(look, &c.member.name) = Some((points * EMU).round() as i64);
                    Ok(())
                })
            });
        }
        for member in ["SpaceWithin", "SpaceBefore", "SpaceAfter"] {
            on("ParagraphFormat2", member, Get, |m, t, c| {
                no_args(c)?;
                m.paragraphs_read(t, |all| single(same_space(all, &c.member.name).map(|space| match space {
                    TextSpace::Lines(share) => share as f64 / 100_000.0,
                    TextSpace::Points(points) => points as f64 / 100.0,
                })))
            });
            on("ParagraphFormat2", member, Put, |m, t, c| {
                let value = number(one(c)?)?;
                m.change_paragraphs(t, c, |_, look| {
                    let new = match stated(look, &c.member.name) {
                        TextSpace::Lines(_) if (0.0..=132.0).contains(&value) => TextSpace::Lines((value * 100_000.0).round() as i64),
                        TextSpace::Points(_) if (0.0..=1584.0).contains(&value) => TextSpace::Points((value * 100.0).round() as i64),
                        _ => return Err(bad()),
                    };
                    *space(look, &c.member.name) = Some(new);
                    Ok(())
                })
            });
        }
        for member in ["LineRuleWithin", "LineRuleBefore", "LineRuleAfter"] {
            on("ParagraphFormat2", member, Get, |m, t, c| {
                no_args(c)?;
                m.paragraphs_read(t, |all| same_space(all, &c.member.name).map(|space| matches!(space, TextSpace::Lines(_))).map_or(AutoValue::I4(MIXED), tri))
            });
            on("ParagraphFormat2", member, Put, |m, t, c| {
                let lines = truth(one(c)?)?;
                m.change_paragraphs(t, c, |_, look| {
                    // In the other unit it begins at nothing (Excel 16.0.20729).
                    let new = match (stated(look, &c.member.name), lines) {
                        (TextSpace::Points(_), true) => TextSpace::Lines(0),
                        (TextSpace::Lines(_), false) => TextSpace::Points(0),
                        (held, _) => held,
                    };
                    *space(look, &c.member.name) = Some(new);
                    Ok(())
                })
            });
        }
        on("ParagraphFormat2", "IndentLevel", Get, |m, t, c| {
            no_args(c)?;
            m.paragraphs_read(t, |all| AutoValue::I4(common(all.iter().map(|(_, look)| look.level.unwrap_or(0) as i32 + 1)).unwrap_or(0x8000)))
        });
        on("ParagraphFormat2", "IndentLevel", Put, |m, t, c| {
            let level = geometry::integer(one(c)?)?;
            if !(1..=9).contains(&level) {
                return Err(bad());
            }
            m.change_paragraphs(t, c, |_, look| {
                // The paragraph moves with its level (Excel 16.0.20729).
                look.left = Some(look.left.unwrap_or(0) + (level - 1 - look.level.unwrap_or(0)) * LEVEL).filter(|left| look.left.is_some() || *left != 0);
                look.level = Some(level - 1);
                Ok(())
            })
        });
        on("ParagraphFormat2", "BaselineAlignment", Get, |m, t, c| {
            no_args(c)?;
            m.paragraphs_read(t, |all| whole_number(common(all.iter().map(|(_, look)| {
                look.on_line.as_deref().and_then(|name| ON_LINE.iter().position(|held| *held == name)).map_or(5, |at| at as i32 + 1)
            }))))
        });
        on("ParagraphFormat2", "BaselineAlignment", Put, |m, t, c| {
            let name = named(&ON_LINE, geometry::integer(one(c)?)? - 1)?;
            m.change_paragraphs(t, c, |_, look| {
                look.on_line = Some(name.clone());
                Ok(())
            })
        });
        on("ParagraphFormat2", "HangingPunctuation", Get, |m, t, c| {
            no_args(c)?;
            m.paragraphs_read(t, |all| common(all.iter().map(|(_, look)| look.hanging)).map_or(AutoValue::I4(MIXED), |own| tri(own.unwrap_or(true))))
        });
        on("ParagraphFormat2", "HangingPunctuation", Put, |m, t, c| {
            let on = truth(one(c)?)?;
            m.change_paragraphs(t, c, |_, look| {
                look.hanging = Some(on);
                Ok(())
            })
        });
        on("ParagraphFormat2", "TextDirection", Get, |m, t, c| {
            no_args(c)?;
            m.paragraphs_read(t, |all| whole_number(common(all.iter().map(|(_, look)| look.right_to_left.map_or(MIXED, |back| 1 + i32::from(back))))))
        });
        on("ParagraphFormat2", "TextDirection", Put, |m, t, c| {
            let back = match geometry::integer(one(c)?)? { 1 => false, 2 => true, _ => return Err(bad()) };
            m.change_paragraphs(t, c, |_, look| {
                look.right_to_left = Some(back);
                Ok(())
            })
        });
    }
}

fn indent<'a>(look: &'a mut ParagraphLook, member: &str) -> &'a mut Option<i64> {
    match member {
        "LeftIndent" => &mut look.left,
        "RightIndent" => &mut look.right,
        _ => &mut look.first,
    }
}

/// The distance that a member of ParagraphFormat2 is about, by the end of its name.
fn space<'a>(look: &'a mut ParagraphLook, member: &str) -> &'a mut Option<TextSpace> {
    if member.ends_with("Within") {
        &mut look.within
    } else if member.ends_with("Before") {
        &mut look.before
    } else {
        &mut look.after
    }
}

/// The distance, or what it is where the paragraph states none: a line from one to the next, and nothing around.
fn stated(look: &ParagraphLook, member: &str) -> TextSpace {
    let usual = if member.ends_with("Within") { TextSpace::Lines(100_000) } else { TextSpace::Points(0) };
    space(&mut look.clone(), member).unwrap_or(usual)
}

/// The distance that all paragraphs have; one that states none differs from one that states the usual.
fn same_space(all: &[(Option<&str>, &ParagraphLook)], member: &str) -> Option<TextSpace> {
    common(all.iter().map(|(_, look)| *space(&mut (*look).clone(), member))).and_then(|_| all.first()).map(|(_, look)| stated(look, member))
}

impl Letters {
    /// The pieces of `place` that a range counts and takes one by one.
    fn units_at(&self, unit: TextUnit, place: Range<usize>) -> Vec<Range<usize>> {
        match unit {
            TextUnit::Whole => vec![place],
            // One for each UTF-16 unit, as `Start` and `Length` count. Both of a letter of two are the whole letter
            // (Excel 16.0.20729).
            TextUnit::Characters => place.flat_map(|at| std::iter::repeat_n(at..at + 1, self.letters[at].units())).collect(),
            TextUnit::Runs => self.runs(place),
            TextUnit::Paragraphs => {
                let all = self.paragraphs();
                let last = all.len() - 1;
                all.into_iter().enumerate()
                    // The end of a paragraph belongs to it.
                    .map(|(index, own)| own.start.max(place.start)..(own.end + usize::from(index < last)).min(place.end))
                    .filter(|own| own.start < own.end)
                    .collect()
            }
        }
    }
}

/// A member of `Font2` that says more than the older `Font`; `None` for one that both have. `shown` gives the
/// typeface that a name stands for.
pub(super) fn font2_value(fonts: &[ShapeTextRun], member: &str, shown: &dyn Fn(Option<&str>) -> String) -> Option<AutoValue> {
    let all = || fonts.iter().map(|font| &font.look);
    // Only the weight, the slant, the typefaces, the color and the kerning say that the parts differ; the others are
    // those of the first (Excel 16.0.20729).
    let first = fonts.first()?;
    let flag = |on: &dyn Fn(&calc_doc_model::RunLook) -> bool| tri(on(&first.look));
    let name = |own: &dyn Fn(&ShapeTextRun) -> Option<String>, usual: &str| {
        AutoValue::text(&common(fonts.iter().map(own)).map_or_else(String::new, |own| own.unwrap_or_else(|| usual.to_owned())))
    };
    Some(match member {
        "UnderlineStyle" => AutoValue::I4(match &first.look.underline {
            Some(own) => place_in(&UNDERLINES, Some(own)),
            None if first.underline => 2,
            None => 0,
        }),
        "Strike" => AutoValue::I4(place_in(&STRIKES, first.look.strike.as_deref())),
        "StrikeThrough" => flag(&|look| place_in(&STRIKES, look.strike.as_deref()) == 1),
        "DoubleStrikeThrough" => flag(&|look| place_in(&STRIKES, look.strike.as_deref()) == 2),
        "Caps" => AutoValue::I4(place_in(&CAPS, first.look.caps.as_deref())),
        "Allcaps" => flag(&|look| look.caps.as_deref() == Some("all")),
        "Smallcaps" => flag(&|look| look.caps.as_deref() == Some("small")),
        "BaselineOffset" => AutoValue::R4((first.look.baseline.unwrap_or(0) as f64 / 100_000.0) as f32),
        "Superscript" => flag(&|look| look.baseline.unwrap_or(0) > 0),
        "Subscript" => flag(&|look| look.baseline.unwrap_or(0) < 0),
        "Spacing" => AutoValue::R4((first.look.spacing.unwrap_or(0) as f64 / 100.0) as f32),
        // One that states none differs from one that states 0.
        "Kerning" => single(common(all().map(|look| look.kerning)).map(|own| own.unwrap_or(0) as f64 / 100.0)),
        "NameAscii" => AutoValue::text(&common(fonts.iter().map(|font| font.face.as_deref())).map_or_else(String::new, shown)),
        "NameFarEast" => name(&|font| font.look.east_asian.clone(), "+mn-ea"),
        "NameComplexScript" => name(&|font| font.look.complex.clone(), "+mn-cs"),
        "NameOther" => name(&|font| font.look.symbol.clone(), ""),
        _ => return None,
    })
}

/// A typeface; an empty name takes the text's own away.
pub(super) fn face(value: &AutoValue) -> Result<Option<String>, AutoError> {
    Ok(Some(text_arg(value)?).filter(|name| !name.is_empty() && !name.chars().any(char::is_control)))
}

/// Set such a member; `false` for one that both have.
pub(super) fn put_font2(font: &mut ShapeTextRun, member: &str, value: &AutoValue) -> Result<bool, AutoError> {
    let look = &mut font.look;
    let points = |most: f64| {
        let points = number(value)?;
        if (-most..=most).contains(&points) { Ok((points * 100.0).round() as i64) } else { Err(bad()) }
    };
    match member {
        "UnderlineStyle" => {
            let line = named(&UNDERLINES, geometry::integer(value)?)?;
            font.underline = line == "sng";
            look.underline = Some(line).filter(|line| !matches!(line.as_str(), "none" | "sng"));
        }
        "Strike" => look.strike = Some(named(&STRIKES, geometry::integer(value)?)?),
        "StrikeThrough" | "DoubleStrikeThrough" => {
            let kind = if member == "StrikeThrough" { 1 } else { 2 };
            look.strike = Some(STRIKES[if truth(value)? { kind } else { 0 }].to_owned());
        }
        "Caps" => look.caps = Some(named(&CAPS, geometry::integer(value)?)?),
        "Allcaps" | "Smallcaps" => {
            let kind = if member == "Allcaps" { 2 } else { 1 };
            look.caps = Some(CAPS[if truth(value)? { kind } else { 0 }].to_owned());
        }
        "BaselineOffset" => {
            let share = number(value)?;
            if !(-1.0..=1.0).contains(&share) {
                return Err(bad());
            }
            look.baseline = Some((share * 100_000.0).round() as i64);
        }
        // What the Font window gives raised and lowered letters.
        "Superscript" => look.baseline = Some(if truth(value)? { 30_000 } else { 0 }),
        "Subscript" => look.baseline = Some(if truth(value)? { -25_000 } else { 0 }),
        "Size" => {
            let points = number(value)?;
            if points > 0.0 && points < 1.0 {
                return Err(failed());
            }
            if !(1.0..=4000.0).contains(&points) {
                return Err(bad());
            }
            font.size = (points * 100.0).round() as i64;
        }
        "Spacing" => look.spacing = Some(points(4000.0)?),
        "Kerning" => look.kerning = Some(Some(points(4000.0)?).filter(|points| *points >= 0).ok_or_else(failed)?),
        "NameAscii" => font.face = face(value)?,
        "NameOther" => look.symbol = face(value)?,
        "NameFarEast" => look.east_asian = face(value)?,
        "NameComplexScript" => look.complex = face(value)?,
        _ => return Ok(false),
    }
    Ok(true)
}
