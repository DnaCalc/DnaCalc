//! Signed, read-only expression structure over one workbook cell.

use crate::Session;
use calc_skin::{Budget, grid::Key};
use dna_ext_sdk::{
    ExtensionError, InstalledExtension, Publisher, SignedExtension, SlotKind, verify,
};
use dna_skin_runtime::client::PAGE_BUDGET;
use leptos::prelude::*;

const PUBLISHER: &str = "DNA Kode";
const PACKAGE: &[u8] = include_bytes!("../../dna-ext-sdk/extensions/live-tree.dnaext");
const PACKAGE_KEY: [u8; 32] = *include_bytes!("../../dna-ext-sdk/extensions/live-tree.pub");
pub(crate) const ID: &str = "dnakode.live-tree";

/// Bounds expression queries that may read the same workbook range for several bindings.
pub const EXPRESSION_BUDGET: Budget = Budget {
    millis: 2_000,
    ..PAGE_BUDGET
};

fn review() -> Result<SignedExtension, ExtensionError> {
    let signed = verify(
        PACKAGE,
        &[Publisher {
            name: PUBLISHER,
            key: PACKAGE_KEY,
        }],
    )?;
    let manifest = signed.manifest();
    if manifest.id != ID
        || manifest.read_slots.len() != 1
        || manifest.read_slots.get("expression") != Some(&SlotKind::Expression)
        || !manifest.write_slots.is_empty()
    {
        return Err(ExtensionError::Manifest(
            "The Live Tree package has unexpected slot permissions.".into(),
        ));
    }
    Ok(signed)
}

/// The extensions that ship installed, with the version each signed package names.
pub(crate) fn installed() -> std::collections::BTreeMap<String, String> {
    review().ok().map(|package| (ID.to_owned(), package.manifest().version.clone())).into_iter().collect()
}

pub fn live_tree(session: Session, at: Key) -> impl IntoView {
    let approval = session.live_tree_approval();
    let workbook = untrack(|| session.stamp()).map(|stamp| stamp.workbook);
    let installed = approval
        .get_untracked()
        .is_some_and(|(book, _)| Some(book) == workbook);
    let signed = if installed {
        None
    } else {
        match review() {
            Ok(package) => Some(package),
            Err(error) => return view! { <p role="status">{error.to_string()}</p> }.into_any(),
        }
    };
    let identity = signed.as_ref().map(|signed| {
        let manifest = signed.manifest();
        format!(
            "{} {} · {}",
            manifest.id, manifest.version, manifest.publisher
        )
    });
    let pending = StoredValue::new(signed);
    view! {
        <section class="dna-live-tree" aria-label="Expression structure">
            <h3>"Expression structure"</h3>
            {move || match approval.get() {
                Some((book, extension)) if Some(book) == workbook => render(session, at, extension),
                _ => view! {
                    <div data-dnaext-review=ID>
                        <p>{identity.clone()}</p>
                        <p>"Read expression structure for Live Tree’s bound cells in this workbook"</p>
                        <button type="button" disabled=workbook.is_none() on:click=move |_| {
                            if let Some(book) = workbook
                                && session.stamp().is_some_and(|stamp| stamp.workbook == book)
                                && let Some(signed) = pending.try_update_value(Option::take).flatten()
                            {
                                approval.set(Some((book, signed.approve())));
                            }
                        }>"Allow Live Tree"</button>
                    </div>
                }.into_any(),
            }}
        </section>
    }
    .into_any()
}

#[cfg(not(target_arch = "wasm32"))]
fn render(_session: Session, _at: Key, _extension: InstalledExtension) -> AnyView {
    view! { <p role="status">"Live Tree needs a browser or WebView2 Worker."</p> }.into_any()
}

#[cfg(target_arch = "wasm32")]
fn render(session: Session, at: Key, extension: InstalledExtension) -> AnyView {
    use crate::Live;
    use calc_skin::{Evidence, Provenance, Shown, query};
    use dna_ext_sdk::{Bindings, RenderJob, RenderTree, SlotValue};
    use std::collections::BTreeMap;

    let trace = session.following_with_budget::<query::ExpressionTree>(EXPRESSION_BUDGET);
    let job = StoredValue::new_local(None::<RenderJob>);
    let result = RwSignal::new(None::<Result<RenderTree, String>>);
    Effect::new(move |_| {
        job.set_value(None);
        result.set(None);
        let answer = match trace.at(Some(query::ExpressionTree { at })) {
            Live::Ready(answer) => answer,
            Live::Refused(reason) => {
                result.set(Some(Err(crate::refusal_text(reason))));
                return;
            }
            Live::Idle | Live::Loading | Live::Outdated => return,
        };
        let (body, stamp) = match answer.body {
            Evidence::Derived { body, at, .. } | Evidence::Observed { body, at, .. } => (body, at),
            Evidence::Unavailable { reason } => {
                result.set(Some(Err(reason)));
                return;
            }
        };
        let bindings = Bindings {
            stamp,
            coverage: answer.coverage,
            slots: BTreeMap::from([(
                "expression".into(),
                Shown {
                    value: SlotValue::Expression(body),
                    provenance: Provenance::Calculated { calc: stamp.calc },
                },
            )]),
        };
        match extension.render(&bindings, move |response| {
            let _ = result.try_set(Some(
                response
                    .map(|output| output.tree)
                    .map_err(|error| error.to_string()),
            ));
        }) {
            Ok(render) => job.set_value(Some(render)),
            Err(error) => result.set(Some(Err(error.to_string()))),
        }
    });
    view! {
        {move || match result.get() {
            Some(Ok(tree)) => view! {
                <div data-dnaext-render=ID>{crate::extension::render_tree(tree)}</div>
            }.into_any(),
            Some(Err(reason)) => view! { <p role="status">{reason}</p> }.into_any(),
            None => view! { <p role="status">"Reading expression structure…"</p> }.into_any(),
        }}
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn packaged_live_tree_verifies_its_read_only_manifest() {
        let signed = review().expect("the bundled Live Tree verifies");
        let manifest = signed.manifest();
        assert_eq!(manifest.publisher, "DNA Kode");
        assert_eq!(manifest.version, "1.0.0");
        assert_eq!(manifest.read_slots["expression"], SlotKind::Expression);
        assert!(manifest.write_slots.is_empty());
    }
}
