//! Strand rendering for validated extension output.

use dna_ext_sdk::RenderTree;
use leptos::prelude::*;

pub(crate) fn render_tree(tree: RenderTree) -> AnyView {
    match tree {
        RenderTree::Stack(children) => children.into_iter().map(render_tree).collect_view().into_any(),
        RenderTree::Text(text) => view! { <p>{text}</p> }.into_any(),
        RenderTree::Table { headers, rows } => view! {
            <table>
                <thead><tr>{headers.into_iter()
                    .map(|header| view! { <th scope="col">{header}</th> }).collect_view()}</tr></thead>
                <tbody>{rows.into_iter().map(|row| {
                    let mut cells = row.cells.into_iter();
                    view! {
                        <tr data-depth=row.depth>
                            {cells.next().map(|first| view! {
                                <td style:padding-inline-start=format!("{}ch", 2 * row.depth)>
                                    <code>{first}</code>
                                </td>
                            })}
                            {cells.map(|cell| view! { <td>{cell}</td> }).collect_view()}
                        </tr>
                    }
                }).collect_view()}</tbody>
            </table>
        }.into_any(),
    }
}
