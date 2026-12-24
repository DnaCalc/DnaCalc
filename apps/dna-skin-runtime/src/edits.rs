//! The commands that are one edit of what is selected: which edit each of them makes. Every window uses this table, the
//! page and the terminal alike, so that a command does the same in all of them.
//!
//! A rule sees only what the window knows already, and does nothing itself. A command that first asks something is not
//! here. Where a command is registered, it has its name, its condition and its keys; its name also names the step in the
//! undo list.

use calc_skin::grid::Area;
use calc_skin::{BorderSide, BorderStroke, ClearWhat, FillDirection, ModelChange};

/// What a command works on.
#[derive(Clone, Copy, Debug)]
pub struct Given<'a> {
    /// The selected cells. Empty when the selection is of something else.
    pub selected: &'a [Area],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Change(ModelChange),
    /// The person looks at the outcome before it is made.
    Review(ModelChange),
}

/// The edit for what is selected, or the reason that there is none.
pub type Rule = fn(&Given) -> Result<Edit, &'static str>;

/// The rule of a command. `None` for a command that is no such edit.
pub fn rule(command: &str) -> Option<Rule> {
    Some(match command {
        "grid.fill-down" => |given| fill(given, FillDirection::Down),
        "grid.fill-right" => |given| fill(given, FillDirection::Right),
        "grid.fill-up" => |given| fill(given, FillDirection::Up),
        "grid.fill-left" => |given| fill(given, FillDirection::Left),
        "grid.flash-fill" => |given| Ok(Edit::Review(ModelChange::FlashFill { selected: given.one(TO_FILL)? })),

        "grid.all-borders" => |given| border(given, |selected| ModelChange::SetAllBorders { selected }),
        "grid.outline-border" => |given| border(given, |selected| ModelChange::SetOutlineBorder { selected }),
        "grid.thick-outside-borders" => |given| border(given, |selected| ModelChange::SetThickOutlineBorder { selected }),
        "grid.no-border" => |given| border(given, |selected| ModelChange::ClearBorders { selected }),
        "grid.top-border" => |given| side(given, BorderSide::Top),
        "grid.bottom-border" => |given| side(given, BorderSide::Bottom),
        "grid.left-border" => |given| side(given, BorderSide::Left),
        "grid.right-border" => |given| side(given, BorderSide::Right),
        "grid.double-bottom-border" => |given| across(given, false, BorderStroke::Double),
        "grid.thick-bottom-border" => |given| across(given, false, BorderStroke::Thick),
        "grid.top-bottom-border" => |given| across(given, true, BorderStroke::Thin),
        "grid.top-thick-bottom-border" => |given| across(given, true, BorderStroke::Thick),
        "grid.top-double-bottom-border" => |given| across(given, true, BorderStroke::Double),

        "grid.clear-contents" => |given| Ok(Edit::Change(ModelChange::ClearContents { areas: given.some(TO_CLEAR)? })),
        "grid.clear-all" => |given| clear(given, ClearWhat::All),
        "grid.clear-formats" => |given| clear(given, ClearWhat::Formats),
        "grid.clear-rules" => |given| clear(given, ClearWhat::ConditionalRules),
        _ => return None,
    })
}

const TO_FILL: &str = "Select one worksheet range to fill.";
const TO_FORMAT: &str = "Select one worksheet range to format.";
const TO_CLEAR: &str = "Select worksheet cells to clear.";

impl Given<'_> {
    fn one(&self, refusal: &'static str) -> Result<Area, &'static str> {
        match self.selected {
            [area] => Ok(*area),
            _ => Err(refusal),
        }
    }

    fn some(&self, refusal: &'static str) -> Result<Vec<Area>, &'static str> {
        if self.selected.is_empty() { Err(refusal) } else { Ok(self.selected.to_vec()) }
    }
}

fn fill(given: &Given, direction: FillDirection) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::FillRange { selected: given.one(TO_FILL)?, direction }))
}

fn border(given: &Given, change: fn(Area) -> ModelChange) -> Result<Edit, &'static str> {
    Ok(Edit::Change(change(given.one(TO_FORMAT)?)))
}

fn side(given: &Given, side: BorderSide) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::SetSideBorder { selected: given.one(TO_FORMAT)?, side }))
}

fn across(given: &Given, top: bool, bottom: BorderStroke) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::SetHorizontalBorders { selected: given.one(TO_FORMAT)?, top, bottom }))
}

fn clear(given: &Given, what: ClearWhat) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::Clear { areas: given.some(TO_CLEAR)?, what }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::Key;

    fn area(top: u32, bottom: u32) -> Area {
        Area(Key(1, 0, top, 1), Key(1, 0, bottom, 2))
    }

    fn edit(command: &str, selected: &[Area]) -> Result<Edit, &'static str> {
        rule(command).unwrap()(&Given { selected })
    }

    #[test]
    fn an_edit_takes_the_selection_it_can_work_on_and_refuses_another() {
        let (one, two) = ([area(1, 4)], [area(1, 4), area(7, 8)]);
        assert_eq!(
            edit("grid.fill-down", &one),
            Ok(Edit::Change(ModelChange::FillRange { selected: one[0], direction: FillDirection::Down })),
        );
        assert_eq!(edit("grid.fill-down", &two), Err("Select one worksheet range to fill."));
        assert_eq!(edit("grid.top-border", &[]), Err("Select one worksheet range to format."));
        assert_eq!(edit("grid.clear-contents", &two), Ok(Edit::Change(ModelChange::ClearContents { areas: two.to_vec() })));
        assert_eq!(edit("grid.clear-all", &[]), Err("Select worksheet cells to clear."));
        assert!(matches!(edit("grid.flash-fill", &one), Ok(Edit::Review(_))));
        assert!(rule("grid.move-down").is_none());
    }
}
