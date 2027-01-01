//! The cells that a text shows with `{=Sheet!B5}`. The text keeps what its author wrote, and beside it stands an
//! anchor on those cells, so the sentence goes on showing them when their worksheet or its rows change. A name is
//! followed by its name, as in a formula.

use super::*;
use calc_skin::{Change, Notation, PresentationChange};

/// What the text calls the cells, and where they are.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Link {
    text: String,
    anchor: AnchorId,
}

/// What a text shows for cells that no longer exist.
pub(super) const BROKEN: &str = "#REF!";

impl Link {
    pub(super) fn on(links: &[Self], snapshot: &Snapshot, sheet: Sheet) -> bool {
        links.iter().any(|link| snapshot.part.body.anchor_on(link.anchor, sheet))
    }
}

/// The text with each `{=…}` that `to` gives another wording for.
fn reworded(text: &str, mut to: impl FnMut(&str) -> Option<String>) -> String {
    let (mut done, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once("{=") {
        let Some((address, tail)) = after.split_once('}') else { break };
        let word = to(address.trim()).unwrap_or_else(|| address.to_owned());
        done.extend([before, "{=", &word, "}"]);
        rest = tail;
    }
    done + rest
}

/// What an address of a text means: `None` when the text has no anchor for it, and `Some(None)` when its cells are gone.
pub(super) fn linked(snapshot: &Snapshot, links: &[Link], address: &str) -> Option<Option<SourceRef>> {
    let link = links.iter().find(|link| link.text == address)?;
    Some(snapshot.source(link.anchor).cloned())
}

/// The text as its author sees it in the editor: the cells it shows, as they are called now.
pub(super) fn words(session: Session, snapshot: &Snapshot, kind: &Kind) -> Option<String> {
    let Kind::Prose { markdown, links } = kind else { return None };
    Some(reworded(markdown, |address| {
        Some(match linked(snapshot, links, address)? {
            Some(source) if parsed(session, address).as_ref() == Some(&source) => return None,
            Some(source) => stage::reference(session, &source)?,
            None => BROKEN.into(),
        })
    }))
}

fn parsed(session: Session, address: &str) -> Option<SourceRef> {
    match SourceRef::parse(address, Notation::A1, &blocks::address_book(session)?).ok()? {
        source @ (SourceRef::Cells { .. } | SourceRef::Spill { .. }) => first_cell(&source).map(|_| source),
        _ => None,
    }
}

/// Binds the cells that the text shows. An anchor that is there already is used again.
pub(super) fn link(session: Session, snapshot: &Snapshot, before: &[Link], text: &str) -> Result<(Vec<Link>, Vec<Change>), String> {
    let mut next = snapshot.next_id()?;
    let (mut links, mut changes) = (Vec::<Link>::new(), Vec::new());
    let mut failed = None;
    reworded(text, |address| {
        let source = parsed(session, address).filter(|_| links.iter().all(|link| link.text != address))?;
        let anchor = before.iter().find(|link| snapshot.source(link.anchor) == Some(&source)).map(|link| link.anchor).unwrap_or_else(|| {
            let anchor = AnchorId(next);
            match next.checked_add(1) {
                Some(after) => next = after,
                None => failed = Some("The workbook has no available Notebook item ID.".to_owned()),
            }
            changes.push(Change::Presentation(PresentationChange::Bind { anchor, source }));
            anchor
        });
        links.push(Link { text: address.to_owned(), anchor });
        None
    });
    failed.map_or(Ok((links, changes)), Err)
}

/// A name that got another name is called so in the texts too, as in every formula.
pub(super) fn rename(chain: &mut Chain, from: &str, to: &str) {
    for item in &mut chain.cells {
        if let Kind::Prose { markdown, .. } = &mut item.kind {
            *markdown = reworded(markdown, |address| (address.to_lowercase() == from.to_lowercase()).then(|| to.to_owned()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_in_a_text_takes_its_new_name() {
        let id = AnchorId(NonZeroU128::MIN);
        let text = "Put {=reserve} aside, {=Reserves} not, {=Reserve";
        let mut chain = Chain { cells: vec![Item::new(id, Kind::Prose { markdown: text.into(), links: vec![] })], ..Chain::default() };
        rename(&mut chain, "Reserve", "BalloonFund");
        let Kind::Prose { markdown, .. } = &chain.cells[0].kind else { unreachable!() };
        assert_eq!(markdown, "Put {=BalloonFund} aside, {=Reserves} not, {=Reserve");
    }
}
