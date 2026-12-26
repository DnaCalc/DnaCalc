//! Worksheet hyperlink activation uses the target on the accepted cell tile.
use calc_skin::{grid::Key, CellHyperlink, HyperlinkTarget, Refusal, Revision, Stamp, WorkbookId};
use dna_kit::{Invocation, Session, ViewCommand, commands::CommandId};

pub(super) const FOLLOW: &str = "grid.follow-hyperlink";

pub(super) fn command(view: &dna_kit::view::Scope, session: Session) -> ViewCommand {
    ViewCommand::new(view, FOLLOW, "Follow hyperlink", &[], move |invocation| {
        let (workbook, revision, target, cell): (WorkbookId, Revision, HyperlinkTarget, Option<Key>) =
            serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose a linked cell.")?;
        if !session
            .stamp()
            .is_some_and(|stamp| stamp.workbook == workbook && stamp.model == revision)
        {
            session.refuse(Refusal::StaleSelection);
            return Ok(());
        }
        match target {
            HyperlinkTarget::Internal(location) => {
                session.go_to(location.trim_start_matches('#').to_owned());
            }
            HyperlinkTarget::External {
                mut address,
                location,
            } => {
                let browser_link = address.split_once(':').is_some_and(|(scheme, _)| {
                    ["http", "https", "mailto"]
                        .iter()
                        .any(|kind| scheme.eq_ignore_ascii_case(kind))
                }) && !address.chars().any(char::is_control);
                if !browser_link {
                    session.refuse(Refusal::NotModelled {
                        owner: "dc-7e5b6".into(),
                        what: "Opening this kind of external worksheet hyperlink".into(),
                    });
                    return Ok(());
                }
                if let Some(location) = location
                    .filter(|value| !value.is_empty() && !value.chars().any(char::is_control))
                {
                    if let Some(fragment) = address.find('#') {
                        address.truncate(fragment);
                    }
                    address.push('#');
                    address.push_str(&location);
                }
                leptos::web_sys::window()
                    .ok_or("The workbook window is unavailable.")?
                    .open_with_url_and_target_and_features(
                        &address,
                        "_blank",
                        "noopener,noreferrer",
                    )
                    .map_err(|_| "The browser could not open the hyperlink.")?;
            }
        }
        // Its macros and add-ins hear of a cell's link, once the page has gone where it leads.
        if let Some(cell) = cell {
            session.link_followed(cell);
        }
        Ok(())
    })
            .args(dna_kit::commands::Args::Any)
    .when("mode:ready")
}

/// Follow `link`, which is that of `cell`, or of a shape.
pub(super) fn follow(session: Session, stamp: Stamp, link: &CellHyperlink, cell: Option<Key>) {
    let _ = session.run(&Invocation {
        command: CommandId::new(FOLLOW),
        args: serde_json::json!([stamp.workbook, stamp.model, link.target, cell]),
    });
}
