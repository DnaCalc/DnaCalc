//! Where the view begins in a workbook without a calculation: small models from three fields, each written as ordinary
//! cells on a worksheet of its own.

use crate::edits;
use crate::state::{self, State};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{CellFormatting, Change, ModelChange};
use dna_kit::Session;
use dna_kit::changes::{enter, on_new_sheet, once_shown, submit, told};
use leptos::prelude::*;

struct Ready {
    id: &'static str,
    name: &'static str,
    what: &'static str,
    /// The text of each row's first cell, and what stands beside it.
    rows: &'static [(&'static str, &'static str)],
    /// The number format of the calculated cells, and the first row that has one.
    shown: (&'static str, u32),
}

const READY: [Ready; 3] = [
    Ready {
        id: "product", name: "New product", what: "Does the price earn back what we spend?", shown: ("#,##0.0", 10),
        rows: &[
            ("New product", ""),
            ("Price", "40"), ("Customers at that price", "9,000"), ("Customers lost for each 1 more", "150"), ("Price to begin with", "40"),
            ("Cost of one", "22"), ("Yearly fixed costs", "95,000"), ("Investment", "180,000"),
            ("", ""),
            ("Customers", "=MAX(0,B3-B4*(B2-B5))"), ("Profit in a year", "=B10*(B2-B6)-B7"), ("Years to earn it back", "=IF(B11>0,B8/B11,NA())"),
            ("Gain after five years", "=5*B11-B8"),
        ],
    },
    Ready {
        id: "loan", name: "House loan", what: "What moves the payment, and the interest over all the years?", shown: ("#,##0", 7),
        rows: &[
            ("House loan", ""),
            ("Price of the house", "1,800,000"), ("Own money", "10.00%"), ("Yearly rate", "11.00%"), ("Years", "20"),
            ("", ""),
            ("Loan", "=B2*(1-B3)"), ("Monthly payment", "=-PMT(B4/12,B5*12,B7)"), ("Interest over all years", "=-PMT(B4/12,B5*12,B7)*B5*12-B7"),
        ],
    },
    Ready {
        id: "beam", name: "Steel beam", what: "How deep must a floor beam be before it stops bending too far?", shown: ("#,##0.0", 10),
        rows: &[
            ("Steel beam on two supports", ""),
            ("Span, m", "6"), ("Load, kN for each m", "12"), ("Depth, mm", "250"), ("Width, mm", "125"), ("Flange, mm", "9"), ("Web, mm", "6"),
            ("Stiffness of steel, GPa", "200"),
            ("", ""),
            ("Second moment, mm4", "=(B5*B4^3-(B5-B7)*(B4-2*B6)^3)/12"),
            ("Deflection, mm", "=5*B3*(B2*1000)^4/(384*B8*1000*B10)"), ("Stress, MPa", "=B3*(B2*1000)^2/8*(B4/2)/B10"),
        ],
    },
];

fn make(session: Session, state: State, ready: &'static Ready) -> Result<(), String> {
    const LABEL: &str = "Make a model to try";
    // The workbook takes a format as a change of its own, for the worksheet that was made.
    let made = StoredValue::new(None);
    let formats = once_shown(session, move || {
        let sheet: Sheet = made.get_value().ok_or("The new worksheet is not there.")?;
        let at = |row| Key(sheet.0, sheet.1, row, 2);
        submit(session, LABEL, vec![Change::Model(ModelChange::FormatCells {
            areas: vec![Area(at(ready.shown.1), at(ready.rows.len() as u32))],
            format: Box::new(CellFormatting { number_format: Some(ready.shown.0.into()), ..Default::default() }),
        })], || {})
    });
    on_new_sheet(session, ready.name, LABEL, move |sheet, _| {
        made.set_value(Some(sheet));
        ready.rows.iter().enumerate().flat_map(|(row, (label, value))| [(1, *label), (2, *value)].map(|(column, text)| (row, column, text)))
            .filter(|(_, _, text)| !text.is_empty())
            .map(|(row, column, text)| enter(Key(sheet.0, sheet.1, row as u32 + 1, column), text))
            // The choice stays when another model is opened after this one. A view that can't be written shows it all the same.
            .chain(state::written(session, state).unwrap_or_default()).collect()
    }, formats)
}

pub(crate) fn page(session: Session, state: State) -> impl IntoView {
    view! {
        <div class="dna-whatif-start" data-what-if="start">
            <h2>"What if?"</h2>
            <p>
                "This view shows how the results of a workbook follow its inputs, and cases beside each other. It looks for formulas that read a number in a cell, and found none here. An empty cell is no input: type a number in it on the worksheet first. Numbers in a list of more than 100 rows are data to it, and no inputs."
            </p>
            {edits::writable(session).then(|| view! {
                <p>"Begin with a small model, and change it on the worksheet as you like:"</p>
                <div class="dna-whatif-ready">
                    {READY.iter().map(|ready| view! {
                        <button type="button" data-what-if-ready=ready.id on:click=move |_| {
                            // Who chooses a model to try has said what to look at.
                            state.setting.update(|setting| setting.begun = true);
                            told(session, make(session, state, ready));
                        }>
                            <strong>{ready.name}</strong>
                            <span>{ready.what}</span>
                        </button>
                    }).collect_view()}
                </div>
            })}
        </div>
    }
}
