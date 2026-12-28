//! `Range.End(Direction)` (dc-oxh8w.47): the Ctrl+arrow rules over the occupied cells (inputs, formulas, arrays,
//! spills). A multi-cell or multi-area range starts at the top-left cell of its first area (Excel ww21).
//! Inside a block the result is its last cell in the direction. From an edge or an empty cell it is the next
//! occupied cell, or the sheet's edge when there is no occupied cell in that direction.
use super::*;
use calc_session_types::grid::Direction;

const XL_DOWN: i64 = -4121;
const XL_UP: i64 = -4162;
const XL_TO_LEFT: i64 = -4159;
const XL_TO_RIGHT: i64 = -4161;

impl WorkbookAutomation {
    pub(super) fn register_range_end(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "End", InvokeKind::Get, Self::range_end);
    }

    fn range_end(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 || call.arg(0).is_missing() {
            return Err(geometry::bad_count());
        }
        let direction = match geometry::integer(call.arg(0))? {
            // The last four are Excel 4's numbers (16.0.20729: a cell with 2 goes to the right).
            XL_DOWN | 4 => Direction::Down,
            XL_UP | 3 => Direction::Up,
            XL_TO_LEFT | 1 => Direction::Left,
            XL_TO_RIGHT | 2 => Direction::Right,
            _ => {
                return Err(AutoError::excel(
                    1004,
                    "Application-defined or object-defined error",
                ));
            }
        };
        let mut landed: Option<CellKey> = None;
        self.with_range(target, |access, _, range, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    "Range.End inside a worksheet invocation",
                    "dc-1nbp.6",
                ));
            };
            landed = Some(crate::data_edge(
                session.host(),
                range.areas()[0].first(),
                direction,
            ));
            Ok(AutoValue::Empty)
        })?;
        let at = landed.ok_or_else(geometry::type_mismatch)?;
        self.with_target(target, |access, _| {
            self.acquire(
                access,
                &ReferenceLike::area(GridArea::cell(at)),
                RangeAxis::Cells,
            )
        })
    }
}
