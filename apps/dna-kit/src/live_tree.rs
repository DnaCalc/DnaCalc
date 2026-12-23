//! Formula parts: each part of one cell's formula with its value, drawn by the signed Live Tree extension.

use crate::Session;
use calc_skin::{Budget, grid::Key};
use dna_ext_sdk::{
    ExtensionError, InstalledExtension, Publisher, SignedExtension, SlotKind, verify,
};
use dna_skin_runtime::client::PAGE_BUDGET;
use leptos::prelude::*;
use std::sync::OnceLock;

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

/// The one extension that comes with DNA Calc. It is part of the program, reads one formula and writes
/// nothing, so it runs without a question to the person.
fn bundled() -> Option<InstalledExtension> {
    static BUNDLED: OnceLock<Option<InstalledExtension>> = OnceLock::new();
    BUNDLED.get_or_init(|| review().ok().map(SignedExtension::approve)).clone()
}

const UNAVAILABLE: &str = "The parts of this formula can’t be shown.";

/// The parts of the formula at `at`, each with its value.
pub fn live_tree(session: Session, at: Key) -> impl IntoView {
    view! {
        <section class="dna-live-tree" aria-label="Formula parts">
            {match bundled() {
                Some(extension) => render(session, at, extension),
                None => view! { <p role="status">{UNAVAILABLE}</p> }.into_any(),
            }}
        </section>
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn render(_session: Session, _at: Key, _extension: InstalledExtension) -> AnyView {
    view! { <p role="status">{UNAVAILABLE}</p> }.into_any()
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
    let failed = |error: dna_ext_sdk::ExtensionError| {
        leptos::logging::warn!("Live Tree: {error}");
        UNAVAILABLE.to_owned()
    };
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
                    .map_err(failed),
            ));
        }) {
            Ok(render) => job.set_value(Some(render)),
            Err(error) => result.set(Some(Err(failed(error)))),
        }
    });
    view! {
        {move || match result.get() {
            Some(Ok(tree)) => view! {
                <div data-dnaext-render=ID>{crate::extension::render_tree(tree)}</div>
            }.into_any(),
            Some(Err(reason)) => view! { <p role="status">{reason}</p> }.into_any(),
            None => view! { <p role="status">"Reading the formula…"</p> }.into_any(),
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
        assert!(bundled().is_some());
    }
}
