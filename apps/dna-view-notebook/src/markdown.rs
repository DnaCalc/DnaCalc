//! Markdown as the Notebook shows it: headings, paragraphs, lists, quotes, code, tables and links,
//! with live workbook values where the text says `{=Name}`.

use super::*;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag};

/// One piece of a text, ready to draw. Raw HTML stays visible as text: it never becomes part of the page.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Text(String),
    Code(String),
    Break,
    Rule,
    Mark(bool),
    Part(Part, Vec<Piece>),
}

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Paragraph,
    Heading(u8),
    Quote,
    Bullets,
    Numbers(u64),
    Item,
    CodeBlock,
    Emphasis,
    Strong,
    Struck,
    Link(String),
    Table,
    Head,
    Row,
    Cell,
    /// A kind the Notebook draws as its contents alone.
    Plain,
}

fn part(tag: Tag<'_>) -> Part {
    match tag {
        Tag::Paragraph => Part::Paragraph,
        Tag::Heading { level, .. } => Part::Heading(match level {
            HeadingLevel::H1 => 1,
            HeadingLevel::H2 => 2,
            HeadingLevel::H3 => 3,
            _ => 4,
        }),
        Tag::BlockQuote(_) => Part::Quote,
        Tag::CodeBlock(_) => Part::CodeBlock,
        Tag::List(None) => Part::Bullets,
        Tag::List(Some(first)) => Part::Numbers(first),
        Tag::Item => Part::Item,
        Tag::Emphasis => Part::Emphasis,
        Tag::Strong => Part::Strong,
        Tag::Strikethrough => Part::Struck,
        Tag::Link { dest_url, .. } => Part::Link(dest_url.into_string()),
        Tag::Table(_) => Part::Table,
        Tag::TableHead => Part::Head,
        Tag::TableRow => Part::Row,
        Tag::TableCell => Part::Cell,
        _ => Part::Plain,
    }
}

/// The parser ends a text at each character that could be markup, so `{=A1}` may arrive in pieces.
fn push_text(pieces: &mut Vec<Piece>, text: &str) {
    if let Some(Piece::Text(held)) = pieces.last_mut() {
        held.push_str(text);
    } else {
        pieces.push(Piece::Text(text.into()));
    }
}

/// How deep one part stands in another. The text of what is deeper still stands in the last of them.
const DEEPEST: usize = 32;

fn pieces(events: &mut dyn Iterator<Item = Event<'_>>, room: usize) -> Vec<Piece> {
    let mut beyond = 0usize;
    let mut pieces = Vec::new();
    while let Some(event) = events.next() {
        match event {
            Event::Start(_) if room == 0 => beyond += 1,
            Event::End(_) if beyond > 0 => beyond -= 1,
            Event::Start(tag) => {
                let part = part(tag);
                let inside = self::pieces(events, room - 1);
                pieces.push(Piece::Part(part, inside));
            }
            Event::End(_) => return pieces,
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => push_text(&mut pieces, &text),
            Event::Code(text) => pieces.push(Piece::Code(text.into_string())),
            // A line end inside a paragraph shows as one: people press Enter and expect a new line.
            Event::SoftBreak | Event::HardBreak => pieces.push(Piece::Break),
            Event::Rule => pieces.push(Piece::Rule),
            Event::TaskListMarker(done) => pieces.push(Piece::Mark(done)),
            _ => {}
        }
    }
    pieces
}

fn read(text: &str) -> Vec<Piece> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    pieces(&mut Parser::new_ext(text, options), DEEPEST)
}

/// Only addresses that open a page or a mail; anything else stays plain text.
fn safe(address: &str) -> bool {
    ["https://", "http://", "mailto:"].iter().any(|start| {
        address.get(..start.len()).is_some_and(|begin| begin.eq_ignore_ascii_case(start))
    })
}

fn draw(state: State, links: &[prose_links::Link], pieces: Vec<Piece>) -> Vec<AnyView> {
    pieces.into_iter().map(|piece| match piece {
        Piece::Text(text) => stage::chips(state, links, &text).into_any(),
        Piece::Code(text) => view! { <code>{text}</code> }.into_any(),
        Piece::Break => view! { <br/> }.into_any(),
        Piece::Rule => view! { <hr/> }.into_any(),
        Piece::Mark(done) => if done { "☑ " } else { "☐ " }.into_any(),
        Piece::Part(part, inside) => {
            let inside = draw(state, links, inside);
            match part {
                Part::Paragraph => view! { <p>{inside}</p> }.into_any(),
                Part::Heading(1) => view! { <h1>{inside}</h1> }.into_any(),
                Part::Heading(2) => view! { <h2>{inside}</h2> }.into_any(),
                Part::Heading(3) => view! { <h3>{inside}</h3> }.into_any(),
                Part::Heading(_) => view! { <h4>{inside}</h4> }.into_any(),
                Part::Quote => view! { <blockquote>{inside}</blockquote> }.into_any(),
                Part::Bullets => view! { <ul>{inside}</ul> }.into_any(),
                Part::Numbers(first) => view! { <ol start=first.to_string()>{inside}</ol> }.into_any(),
                Part::Item => view! { <li>{inside}</li> }.into_any(),
                Part::CodeBlock => view! { <pre><code>{inside}</code></pre> }.into_any(),
                Part::Emphasis => view! { <em>{inside}</em> }.into_any(),
                Part::Strong => view! { <strong>{inside}</strong> }.into_any(),
                Part::Struck => view! { <s>{inside}</s> }.into_any(),
                Part::Link(address) if safe(&address) => {
                    view! { <a href=address target="_blank" rel="noopener noreferrer">{inside}</a> }.into_any()
                }
                Part::Table => view! { <table>{inside}</table> }.into_any(),
                Part::Head | Part::Row => view! { <tr>{inside}</tr> }.into_any(),
                Part::Cell => view! { <td>{inside}</td> }.into_any(),
                Part::Link(_) | Part::Plain => inside.into_any(),
            }
        }
    }).collect()
}

pub(super) fn rendered(state: State, links: &[prose_links::Link], text: &str) -> Vec<AnyView> {
    draw(state, links, read(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Piece {
        Piece::Text(text.into())
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_usual_markdown_is_read() {
        assert_eq!(read("# Trip\nTwo **weeks**\nin June"), [
            Piece::Part(Part::Heading(1), vec![text("Trip")]),
            Piece::Part(Part::Paragraph, vec![
                text("Two "),
                Piece::Part(Part::Strong, vec![text("weeks")]),
                Piece::Break,
                text("in June"),
            ]),
        ]);
        assert_eq!(read("- one\n- two"), [Piece::Part(Part::Bullets, vec![
            Piece::Part(Part::Item, vec![text("one")]),
            Piece::Part(Part::Item, vec![text("two")]),
        ])]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_live_value_stays_in_one_piece() {
        assert_eq!(read("Costs {=Trip_total!B2} now"), [
            Piece::Part(Part::Paragraph, vec![text("Costs {=Trip_total!B2} now")]),
        ]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn html_and_other_schemes_never_reach_the_page() {
        assert_eq!(read("a <img src=x> b"), [Piece::Part(Part::Paragraph, vec![text("a <img src=x> b")])]);
        assert!(safe("https://dnacalc.com") && safe("MAILTO:a@b.c"));
        assert!(!safe("javascript:alert(1)") && !safe("data:text/html,x"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_text_of_endless_quotes_keeps_its_words() {
        let pieces = read(&format!("{}deep\n\nafter", "> ".repeat(5_000)));
        assert_eq!(pieces.len(), 2);
        let mut at = &pieces[0];
        let mut depth = 1;
        while let Piece::Part(_, inside) = at {
            let Some(first) = inside.first() else { break };
            at = first;
            depth += 1;
        }
        assert_eq!((depth, at), (DEEPEST + 1, &Piece::Text("deep".into())));
    }
}
