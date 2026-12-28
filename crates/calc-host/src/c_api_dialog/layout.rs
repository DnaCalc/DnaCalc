//! Where the items of a dialog box stand, to the pixel at 100%, as in Excel 16.0.20729 of 27 Dec 2026.
//!
//! The table counts in eighths and twelfths of a letter of 6 by 13 pixels. Excel rounds those to a quarter and an eighth
//! of a letter first and to pixels after that, so two items can be a pixel nearer than their numbers say.

use super::{Dialog, Item, Kind};

/// The letters of these boxes in Excel, 11 pixels high at 100%.
pub(super) const FONT: (&str, f64) = ("Segoe UI", 8.25);
/// The widths of those letters in pixels. Excel makes an item that has no width as wide as its text.
const LETTERS: [(i32, &str); 10] = [
    (2, ".;"), (3, " !'(),-:I[]il{|}"), (4, "\"J\\fjrt"), (5, "*/6?FLST_csvxyz"), (6, "#$012345789EKPVXYZ^`aekq"), (7, "+ABRbdghnopu"),
    (8, "<=>CDGHNQU~"), (9, "%&Omw"), (10, "M"), (11, "@W"),
];

/// The pixels of a quarter of a letter's width, and of an eighth of its height.
fn across(quarters: i32) -> i32 {
    (quarters * 6 + 2).div_euclid(4)
}
fn down(eighths: i32) -> i32 {
    (eighths * 13 + 4).div_euclid(8)
}
fn quarters(units: f64) -> i32 {
    (units / 2. + 0.5).floor() as i32
}
fn eighths(units: f64) -> i32 {
    (units * 2. / 3. + 0.5).floor() as i32
}

/// The width of a caption. Excel counts the marks of the access key too.
fn wide(text: &str) -> i32 {
    text.chars().map(|letter| LETTERS.iter().find(|(_, letters)| letters.contains(letter)).map_or(7, |(width, _)| *width)).sum()
}

/// Items of one sort: one without a size takes the size that the table gives its neighbour before it.
fn sort(kind: Kind) -> u8 {
    match kind {
        Kind::Button { .. } | Kind::Help => 1,
        Kind::Label => 2,
        Kind::Edit(_) => 3,
        Kind::List { .. } | Kind::Files | Kind::Folders => 4,
        Kind::Check => 5,
        Kind::Option => 6,
        _ => 0,
    }
}

/// Left, top, width and height in pixels.
pub(super) type Pixels = [i32; 4];

/// The height that a list shows: whole rows of 13 pixels.
fn rows(height: i32) -> i32 {
    (height - 4 + 5).div_euclid(13).max(1) * 13 + 4
}

impl Dialog {
    /// Where each item is and the size of the whole box, in pixels at 100%. An item without a place stands below the one
    /// before it. `None` for one that only gives the next ones their place.
    pub(super) fn layout(&self) -> (Vec<Option<Pixels>>, [i32; 2]) {
        let mut places: Vec<Option<Pixels>> = Vec::new();
        // The left side in pixels and the rest in eighths: where the next item stands, and the top of the last one.
        let (mut x, mut y, mut line) = (across(4), 4, 0);
        let (mut right, mut bottom) = (0, 0);
        let mut last: Option<(u8, Option<i32>, Option<i32>)> = None;
        let mut framed: Option<(usize, i32, i32)> = None;
        for item in &self.items {
            let Item { kind, place, .. } = item;
            if *kind == Kind::Nothing || (*kind == Kind::Options && item.text.is_empty()) {
                // A group of options without a text has no frame, and only its place counts.
                if *kind == Kind::Options {
                    x = place[0].map_or(x, |own| across(quarters(own)));
                    y = place[1].map_or(y, eighths);
                    line = y;
                }
                places.push(None);
                continue;
            }
            if !matches!(kind, Kind::Option) {
                self.close_frame(&mut places, framed.take(), &mut bottom);
            }
            let text = wide(&item.text);
            // The gap above and the size.
            let (gap, width, height) = match kind {
                Kind::Button { .. } | Kind::Help => (2, across(36), 14),
                // A label that shows the current folder has its size without its text.
                Kind::Label if item.text.is_empty() => (4, across(80), 8),
                Kind::Label => (4, text + 6, 8),
                Kind::Folder => (4, across(80), 8),
                Kind::Edit(_) | Kind::List { drops: true, .. } => (4, across(80), 12),
                Kind::List { drops: false, .. } | Kind::Files | Kind::Folders => (4, across(80), 56),
                Kind::Option | Kind::Check => (0, text + 22, 11),
                Kind::Group | Kind::Options | Kind::Nothing => (0, text + 24, 11),
                Kind::Icon(_) => (0, across(22), 20),
            };
            let before = last.filter(|before| before.0 == sort(*kind) && before.0 != 0);
            let own_width = place[2].map(|own| across(quarters(own)));
            let own_height = place[3].map(eighths).or_else(|| before?.2);
            let grows = matches!(kind, Kind::Label | Kind::Option | Kind::Check);
            let width = own_width.or_else(|| before.filter(|_| !grows)?.1).unwrap_or(width);
            let height = match kind {
                // The height of a drop-down is that of its open list.
                Kind::List { drops: true, linked } => if *linked { 0 } else { height },
                Kind::Button { .. } | Kind::Help => own_height.unwrap_or(0).max(height),
                _ => own_height.unwrap_or(height),
            };
            let after_label = last.is_some_and(|before| before.0 == sort(Kind::Label));
            last = Some((sort(*kind), own_width.or_else(|| before?.1), own_height));
            let left = place[0].map_or(x, |own| across(quarters(own)));
            let top = match (place[1], place[0]) {
                (Some(own), _) => eighths(own),
                // An edit box stands a little higher than the label before it.
                (None, Some(_)) => line - if matches!(kind, Kind::Edit(_)) && after_label { 2 } else { 0 },
                (None, None) => y + gap,
            };
            let high = down(height);
            let drawn = match kind {
                Kind::List { drops: true, .. } => [left, down(top), width, 22],
                Kind::List { .. } | Kind::Files | Kind::Folders => [left, down(top), width, rows(high)],
                // One with room for more than its line shows whole lines.
                Kind::Edit(_) if height > 12 => [left, down(top), width, (high - 6).div_euclid(13) * 13 + 4],
                // The mark and its text stand in the middle of their height.
                Kind::Edit(_) => [left, down(top), width, 20],
                Kind::Option | Kind::Check => [left, down(top) + (high - 19 + 1).div_euclid(2), width, 19],
                _ => [left, down(top), width, high],
            };
            right = right.max(left + width);
            bottom = bottom.max(top + height);
            line = top;
            (x, y) = match kind {
                Kind::Group | Kind::Options => (left + across(4), top + 9),
                _ => (left, top + height),
            };
            if let Some((_, _, end)) = framed.as_mut() {
                *end = (*end).max(top + height);
            }
            places.push(Some(drawn));
            if *kind == Kind::Options && (place[2].is_none() || place[3].is_none()) {
                framed = Some((places.len() - 1, top, top + 9));
            }
        }
        self.close_frame(&mut places, framed, &mut bottom);
        right = places.iter().flatten().map(|own| own[0] + own[2]).fold(right, i32::max);
        let size = [
            self.size[0].map_or(right + across(4), |own| across(quarters(own))),
            self.size[1].map_or_else(|| down(bottom + 4), |own| down(eighths(own))),
        ];
        (places, size)
    }

    /// A frame with a text around options reaches around them where the table does not give its size.
    fn close_frame(&self, places: &mut [Option<Pixels>], framed: Option<(usize, i32, i32)>, bottom: &mut i32) {
        let Some((at, top, end)) = framed else { return };
        let widest = places[at + 1..].iter().flatten().map(|own| own[2]).max();
        let (Some(widest), Some(frame)) = (widest, places[at].as_mut()) else { return };
        if self.items[at].place[2].is_none() {
            frame[2] = widest + 2 * across(4);
        }
        if self.items[at].place[3].is_none() {
            let height = end + 4 - top;
            frame[3] = down(height);
            *bottom = (*bottom).max(top + height);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Fixed, cell, list};
    use super::*;
    use calc_value::CalcArray;

    /// Excel's own numbers for each box, and ours. Only a width that comes from a text may differ, by two pixels: Excel
    /// moves some letters nearer to each other. The page takes each box too.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn each_item_stands_where_excel_puts_it() {
        // Splitting a CRLF before the next box would leave a lone CR as a table row.
        let places = include_str!("excel_places.txt").replace("\r\n", "\n");
        let boxes = places.split("\n= ").skip(1);
        let mut wrong = Vec::new();
        for own in boxes {
            let (name, lines) = own.split_once('\n').unwrap();
            let rows = lines.lines().filter(|line| !line.is_empty() && !line.starts_with('>'));
            let table = CalcArray::from_rows(rows.map(|row| row.split('\t').map(cell).collect()).collect()).unwrap();
            let excel: Vec<Vec<i32>> = lines.lines().filter_map(|line| line.strip_prefix("> ")).map(|line| line.split(' ').map(|own| own.parse().unwrap()).collect()).collect();
            let dialog = Dialog::new(&table, list, &Fixed, false).unwrap_or_else(|why| panic!("{name}: {why}"));
            let told: serde_json::Value = serde_json::from_str(&dialog.form()).unwrap();
            if let Err(why) = dna_forms::wire::form(&told["form"].to_string()) {
                wrong.push(format!("{name}, the page can't show it: {why}"));
            }
            let (places, size) = dialog.layout();
            let shown = |at: &usize| dialog.items[*at].kind != (Kind::List { linked: true, drops: true }) && places[*at].is_some();
            let shown: Vec<usize> = (0..places.len()).filter(shown).collect();
            let grown = |at: usize| dialog.items[at].place[2].is_none() && !dialog.items[at].text.is_empty();
            let mut ours = vec![(0, size.to_vec(), shown.iter().any(|at| grown(*at)))];
            ours.extend(shown.iter().map(|at| (at + 1, places[*at].unwrap().to_vec(), grown(*at))));
            if ours.len() != excel.len() {
                wrong.push(format!("{name}: {} of {} items", ours.len(), excel.len()));
            }
            for ((at, ours, grown), excel) in ours.into_iter().zip(excel) {
                let near = |(side, (own, excel)): (usize, (&i32, &i32))| own == excel || grown && (at == 0 || side == 2) && (own - excel).abs() <= 2;
                if !ours.iter().zip(&excel).enumerate().all(near) {
                    wrong.push(format!("{name}, item {at}: {ours:?}, Excel {excel:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
