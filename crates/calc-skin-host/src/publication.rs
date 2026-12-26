//! Bounded binary window publications over the skin carrier.

use calc_skin::grid::{Area, Sheet};
use calc_skin::tiles::{MAX_TILE_BYTES, MAX_TILE_RECORDS, TileBatch, TileStamp, encode_tiles};
use calc_skin::{CellWindow, Envelope, Message, Packet, Stamp, WatchId, WorkbookCell};

pub(crate) fn window(
    stamp: Stamp,
    watch: WatchId,
    sequence: u64,
    window: CellWindow,
    remaining: usize,
) -> Result<(Vec<Packet>, usize), String> {
    let tile = TileStamp {
        id: watch.0,
        workbook: stamp.workbook.0,
        transaction: sequence,
        base: sequence - 1,
        next: sequence,
        revision: stamp.model.0,
        geometry_version: sequence,
        style_version: sequence,
        dictionary: sequence,
        reset: true,
        calculation_through: None,
    };
    let mut fragment = TileBatch {
        stamp: tile,
        fragment: 0,
        final_fragment: false,
        geometry: window
            .areas
            .into_iter()
            .map(|area| (Sheet(area.0.0, area.0.1), area))
            .collect(),
        cells: Vec::new(),
        removed: Vec::new(),
    };
    let mut packets = Vec::new();
    let mut total = 0usize;
    let mut push = |part: &TileBatch<WorkbookCell, Area>| -> Result<(), String> {
        let bytes = encode_tiles(part)?;
        total = total
            .saturating_add(bytes.len())
            .saturating_add(part.retained_bytes());
        if total > remaining {
            return Err("The worksheet window exceeds its delivery budget".into());
        }
        packets.push(Packet {
            envelope: Envelope::new(0, Message::Tile(tile)),
            bytes: Some(bytes),
        });
        Ok(())
    };
    for cell in window.cells {
        fragment.cells.push(cell);
        if fragment.cells.len() > MAX_TILE_RECORDS || fragment.retained_bytes() > MAX_TILE_BYTES {
            let last = fragment
                .cells
                .pop()
                .expect("this fragment just received a cell");
            push(&fragment)?;
            fragment.fragment += 1;
            fragment.geometry.clear();
            fragment.cells.clear();
            fragment.cells.push(last);
        }
    }
    fragment.final_fragment = true;
    push(&fragment)?;
    Ok((packets, total))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::Key;
    use calc_skin::tiles::{MAX_PUBLICATION_BYTES, decode_tiles};
    use calc_skin::{
        CalcGeneration, CellHyperlink, HyperlinkTarget, PivotReference, Provenance, RawValue,
        Revision, Shown, WorkbookId,
    };

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn window_fragments_charge_pivot_and_hyperlink_text_on_the_wire() {
        let reference = PivotReference {
            anchor: Key(1, 0, 1, 2),
            measure: "Sum of Amount".into(),
            items: vec![("Region".into(), RawValue::Text(vec![65_000; 2_400]))],
        };
        let link = CellHyperlink {
            target: HyperlinkTarget::Internal("'Details Sheet'!D4".into()),
            tooltip: Some("\u{1}".repeat(2_400)),
        };
        let thread = Box::new(calc_skin::CellReview {
            threaded: true,
            shown: false,
            look: None,
            messages: vec![calc_skin::ReviewMessage {
                author: "Lee".into(), text: "\u{1}".repeat(2_400),
            }],
        });
        for (pivot, hyperlink, review) in [
            (Some(reference), None, None),
            (None, Some(link), None),
            (None, None, Some(thread)),
        ] {
            let cells: Vec<_> = (1..=80).map(|row| WorkbookCell {
                at: Key(1, 0, row, 3),
                input: row.to_string(),
                showable_formula: false,
                shown: Shown {
                    value: RawValue::Number { bits: f64::from(row).to_bits() },
                    provenance: Provenance::Literal,
                },
                text: row.to_string(),
                spill: None,
                style: 0,
                borders: Default::default(),
                alignment: Default::default(),
                general_number: false,
                entered_date: false,
                wrap_text: false,
                font_effects: Default::default(),
                face: None,
                pieces: Vec::new(),
                row_face: None,
                font_color: None,
                solid_fill: None,
                fill_art: None,
                conditional_fill: None,
                mark: None,
                pivot_reference: pivot.clone(),
                hyperlink: hyperlink.clone(),
                review: review.clone(),
            }).collect();
            let stamp = Stamp {
                workbook: WorkbookId(1),
                model: Revision(0),
                view: Revision(0),
                calc: CalcGeneration(0),
            };
            let expected = cells.clone();
            let (packets, _) = window(stamp, WatchId(1), 1, CellWindow {
                areas: Vec::new(),
                cells,
            }, MAX_PUBLICATION_BYTES).unwrap();
            assert!(packets.len() > 1);
            let cells: Vec<_> = packets.into_iter().flat_map(|packet| {
                let bytes = packet.bytes.unwrap();
                assert!(bytes.len() <= MAX_TILE_BYTES);
                decode_tiles::<WorkbookCell, Area>(&bytes).unwrap().cells
            }).collect();
            assert_eq!(expected, cells);
        }
    }
}
