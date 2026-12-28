//! Where the blocks of a model stand: from left to right in the direction of the wires, with the wires that close a
//! loop below. A person can move a block; the rest keep their places.

use crate::blocks::{Into, Kind, Picture, Wire};
use std::collections::BTreeMap;

pub(super) const WIDTH: f64 = 184.0;
const GAP_X: f64 = 84.0;
const GAP_Y: f64 = 26.0;
const MARGIN: f64 = 36.0;
/// The height a long wire takes where it passes between other blocks.
const LANE: f64 = 14.0;
/// The distance between wires that run back below the blocks.
const BUS: f64 = 13.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Place {
    pub x: f64,
    pub y: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Layout {
    pub places: Vec<Place>,
    /// The path of each wire, as SVG writes it, and where its arrow points.
    pub wires: Vec<Path>,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Path {
    pub line: String,
    pub end: (f64, f64),
    pub start: (f64, f64),
    /// It runs back to the left: it closes a loop.
    pub back: bool,
}

pub(super) fn height(kind: Kind) -> f64 {
    match kind {
        Kind::Stock | Kind::Memory => 98.0,
        Kind::Clock => 60.0,
        Kind::Value => 58.0,
        Kind::Range | Kind::Table | Kind::Sheet | Kind::Region | Kind::Missing => 54.0,
        Kind::Run => 74.0,
        _ => 78.0,
    }
}

/// The most blocks without a wire that stand in one column with the rest.
const LOOSE: usize = 4;

/// `moved` holds the places a person chose.
pub(super) fn layout(picture: &Picture, moved: &BTreeMap<usize, (f64, f64)>) -> Layout {
    let joined = |at: &usize| picture.wires.iter().any(|wire| wire.from == *at || wire.to == *at);
    let (held, loose): (Vec<usize>, Vec<usize>) = (0..picture.blocks.len()).partition(joined);
    if loose.len() <= LOOSE {
        return flow(picture, moved);
    }
    // Many blocks that nothing joins would make one long column. They stand in rows below the rest.
    let place = |at: usize| held.iter().position(|&held| held == at).expect("a block with a wire");
    let part = Picture {
        blocks: held.iter().map(|&at| picture.blocks[at].clone()).collect(),
        wires: picture.wires.iter().map(|wire| Wire { from: place(wire.from), to: place(wire.to), ..*wire }).collect(),
        ..Picture::default()
    };
    let drawn = flow(&part, &moved.iter().filter_map(|(at, spot)| Some((held.iter().position(|held| held == at)?, *spot))).collect());
    let mut places = vec![Place::default(); picture.blocks.len()];
    for (&at, spot) in held.iter().zip(&drawn.places) {
        places[at] = *spot;
    }
    let across = ((drawn.width / (WIDTH + GAP_Y)) as usize).max((loose.len() as f64 * 1.6).sqrt().ceil() as usize).clamp(4, 8);
    let mut y = drawn.height.max(MARGIN);
    for row in loose.chunks(across) {
        let tall = row.iter().map(|&at| height(picture.blocks[at].kind)).fold(0.0, f64::max);
        for (column, &at) in row.iter().enumerate() {
            let own = Place { x: MARGIN + column as f64 * (WIDTH + GAP_Y), y, height: height(picture.blocks[at].kind) };
            places[at] = moved.get(&at).map_or(own, |&(x, y)| Place { x, y, ..own });
        }
        y += tall + GAP_Y;
    }
    let edge = |far: &dyn Fn(&Place) -> f64| places.iter().map(far).fold(0.0, f64::max) + MARGIN;
    Layout {
        width: drawn.width.max(edge(&|place| place.x + WIDTH)),
        height: drawn.height.max(edge(&|place| place.y + place.height)),
        wires: drawn.wires,
        places,
    }
}

/// The blocks in columns, each to the right of what it reads.
fn flow(picture: &Picture, moved: &BTreeMap<usize, (f64, f64)>) -> Layout {
    let count = picture.blocks.len();
    if count == 0 {
        return Layout::default();
    }
    let ranks = ranks(picture);
    let columns = ranks.iter().max().map_or(0, |rank| rank + 1);

    // A long wire gets a small place in each column it passes, so that it doesn't run behind blocks.
    #[derive(Clone, Copy)]
    struct Spot { rank: usize, height: f64 }
    let mut spots: Vec<Spot> = (0..count).map(|at| Spot { rank: ranks[at], height: height(picture.blocks[at].kind) }).collect();
    let mut joins = Vec::<(usize, usize)>::new();
    let mut passes: Vec<Vec<usize>> = vec![Vec::new(); picture.wires.len()];
    let mut lanes = BTreeMap::<(usize, usize), usize>::new();
    for (index, wire) in picture.wires.iter().enumerate() {
        if ranks[wire.to] <= ranks[wire.from] {
            continue;
        }
        let mut last = wire.from;
        for rank in ranks[wire.from] + 1..ranks[wire.to] {
            // Wires from one block share their way.
            let spot = *lanes.entry((wire.from, rank)).or_insert_with(|| {
                spots.push(Spot { rank, height: LANE });
                spots.len() - 1
            });
            if !joins.contains(&(last, spot)) {
                joins.push((last, spot));
            }
            passes[index].push(spot);
            last = spot;
        }
        joins.push((last, wire.to));
    }

    let mut order: Vec<Vec<usize>> = vec![Vec::new(); columns];
    for (at, spot) in spots.iter().enumerate() {
        order[spot.rank].push(at);
    }
    let mut middle = vec![0.0; spots.len()];
    let settle = |order: &[Vec<usize>], middle: &mut Vec<f64>| {
        for column in order {
            let mut y = MARGIN;
            for &at in column {
                middle[at] = y + spots[at].height / 2.0;
                y += spots[at].height + GAP_Y;
            }
        }
    };
    settle(&order, &mut middle);
    let mean = |at: usize, middle: &[f64], before: bool, after: bool| {
        let near: Vec<f64> = joins.iter().filter_map(|&(from, to)| match () {
            () if before && to == at => Some(middle[from]),
            () if after && from == at => Some(middle[to]),
            () => None,
        }).collect();
        (!near.is_empty()).then(|| near.iter().sum::<f64>() / near.len() as f64)
    };
    for sweep in 0..8 {
        let forward = sweep % 2 == 0;
        let turn: Vec<usize> = if forward { (0..columns).collect() } else { (0..columns).rev().collect() };
        for rank in turn {
            let keys: BTreeMap<usize, f64> = order[rank].iter().map(|&at| (at, mean(at, &middle, forward, !forward).unwrap_or(middle[at]))).collect();
            order[rank].sort_by(|a, b| keys[a].total_cmp(&keys[b]));
            settle(&order, &mut middle);
        }
    }
    // Each block goes to the height of what it is joined to, as far as its neighbors leave room.
    for sweep in 0..24 {
        let turn: Vec<usize> = if sweep % 2 == 0 { (0..columns).collect() } else { (0..columns).rev().collect() };
        for rank in turn {
            let column = &order[rank];
            let mut wanted: Vec<f64> = column.iter().map(|&at| mean(at, &middle, true, true).unwrap_or(middle[at])).collect();
            for at in 1..column.len() {
                let least = wanted[at - 1] + (spots[column[at - 1]].height + spots[column[at]].height) / 2.0 + GAP_Y;
                if wanted[at] < least {
                    // The two share the distance that they lack.
                    let lack = (least - wanted[at]) / 2.0;
                    for before in &mut wanted[..at] {
                        *before -= lack;
                    }
                    wanted[at] += lack;
                }
            }
            // Moving the ones above may have joined others: from the top, each keeps clear of the one before.
            for at in 1..column.len() {
                let least = wanted[at - 1] + (spots[column[at - 1]].height + spots[column[at]].height) / 2.0 + GAP_Y;
                wanted[at] = wanted[at].max(least);
            }
            for (at, y) in column.iter().zip(wanted) {
                middle[*at] = y;
            }
        }
    }
    // Blocks that nothing joins to the others drift away from them. A band across the whole picture with nothing in
    // it is closed.
    let mut down: Vec<usize> = (0..spots.len()).collect();
    down.sort_by(|&a, &b| (middle[a] - spots[a].height / 2.0).total_cmp(&(middle[b] - spots[b].height / 2.0)));
    let (mut reach, mut closed) = (f64::INFINITY, 0.0);
    for at in down {
        let top = middle[at] - closed - spots[at].height / 2.0;
        closed += (top - reach - GAP_Y).max(0.0);
        middle[at] -= closed;
        reach = if reach.is_finite() { reach.max(middle[at] + spots[at].height / 2.0) } else { middle[at] + spots[at].height / 2.0 };
    }
    let top = (0..spots.len()).map(|at| middle[at] - spots[at].height / 2.0).fold(f64::INFINITY, f64::min);
    let left = |rank: usize| MARGIN + rank as f64 * (WIDTH + GAP_X);
    let places: Vec<Place> = (0..count).map(|at| {
        let own = Place { x: left(ranks[at]), y: (middle[at] - spots[at].height / 2.0 - top + MARGIN).round(), height: spots[at].height };
        moved.get(&at).map_or(own, |&(x, y)| Place { x, y, ..own })
    }).collect();

    let floor = places.iter().map(|place| place.y + place.height).fold(0.0, f64::max);
    let mut backs = 0;
    let wires: Vec<Path> = picture.wires.iter().enumerate().map(|(index, wire)| {
        let (from, to) = (places[wire.from], places[wire.to]);
        // The wires of one side arrive in the order of where they come from.
        let mut arriving: Vec<usize> = (0..picture.wires.len()).filter(|&other| picture.wires[other].to == wire.to).collect();
        arriving.sort_by(|&a, &b| {
            let from = |index: usize| {
                let source = places[picture.wires[index].from];
                (source.x >= to.x, source.y + source.height / 2.0)
            };
            from(a).0.cmp(&from(b).0).then(from(a).1.total_cmp(&from(b).1)).then(a.cmp(&b))
        });
        let port = arriving.iter().position(|&other| other == index).unwrap_or(0) as f64 + 1.0;
        let start = (from.x + WIDTH, from.y + from.height / 2.0);
        let end = (to.x, (to.y + to.height * port / (arriving.len() as f64 + 1.0)).round());
        if end.0 >= start.0 + 16.0 {
            let stays = !moved.contains_key(&wire.from) && !moved.contains_key(&wire.to);
            let mut line = format!("M{} {}", start.0, start.1);
            let mut at = start;
            let curve = |at: (f64, f64), to: (f64, f64)| {
                let bend = ((to.0 - at.0) / 2.0).clamp(12.0, 90.0);
                format!(" C{} {} {} {} {} {}", at.0 + bend, at.1, to.0 - bend, to.1, to.0, to.1)
            };
            for &spot in passes[index].iter().filter(|_| stays) {
                let y = (middle[spot] - top + MARGIN).round();
                let x = left(spots[spot].rank);
                line.push_str(&curve(at, (x, y)));
                line.push_str(&format!(" L{} {y}", x + WIDTH));
                at = (x + WIDTH, y);
            }
            line.push_str(&curve(at, end));
            return Path { line, end, start, back: false };
        }
        // Back to the left: down beside the block, along below all of them, and up.
        let lane = floor + 20.0 + backs as f64 * BUS;
        let out = start.0 + 14.0 + (backs % 5) as f64 * 5.0;
        let back = end.0 - 16.0 - (backs % 5) as f64 * 5.0;
        backs += 1;
        let r = 8.0;
        let up = if end.1 > lane { -1.0 } else { 1.0 };
        let line = format!(
            "M{} {sy} H{} Q{out} {sy} {out} {} V{} Q{out} {lane} {} {lane} H{} Q{back} {lane} {back} {} V{} Q{back} {ey} {} {ey} H{}",
            start.0, out - r, start.1 + r, lane - r, out - r, back + r, lane - r * up, end.1 + r * up, back + r, end.0,
            sy = start.1, ey = end.1,
        );
        Path { line, end, start, back: true }
    }).collect();
    let right = places.iter().map(|place| place.x + WIDTH).fold(0.0, f64::max);
    Layout {
        width: right + MARGIN + 30.0,
        height: floor + MARGIN + backs as f64 * BUS + 10.0,
        places,
        wires,
    }
}

/// The column of each block. The wire that closes a loop orders nothing: the one into a memory's next value, where
/// there is one.
fn ranks(picture: &Picture) -> Vec<usize> {
    let count = picture.blocks.len();
    let mut readers = vec![Vec::new(); count];
    let mut sources = vec![0; count];
    for wire in picture.wires.iter().filter(|wire| wire.into != Into::Next && wire.into != Into::Stop && wire.from != wire.to) {
        readers[wire.from].push(wire.to);
        sources[wire.to] += 1;
    }
    // Depth first from what reads nothing, so that a circle is cut where it comes back.
    let mut starts: Vec<usize> = (0..count).collect();
    starts.sort_by_key(|&at| (sources[at] > 0, at));
    let mut state = vec![0_u8; count];
    let mut kept = Vec::new();
    for start in starts {
        if state[start] != 0 {
            continue;
        }
        state[start] = 1;
        let mut path = vec![(start, 0)];
        while let Some((at, next)) = path.last_mut() {
            let at = *at;
            let Some(&to) = readers[at].get(*next) else {
                state[at] = 2;
                path.pop();
                continue;
            };
            *next += 1;
            match state[to] {
                1 => {}
                seen => {
                    kept.push((at, to));
                    if seen == 0 {
                        state[to] = 1;
                        path.push((to, 0));
                    }
                }
            }
        }
    }
    // What a memory becomes next is fed from the left as well, unless that would close a loop.
    for wire in picture.wires.iter().filter(|wire| wire.into == Into::Next && wire.from != wire.to) {
        let (mut seen, mut onward) = (vec![false; count], vec![wire.to]);
        while let Some(at) = onward.pop() {
            if !std::mem::replace(&mut seen[at], true) {
                onward.extend(kept.iter().filter(|(from, _)| *from == at).map(|(_, to)| *to));
            }
        }
        if !seen[wire.from] {
            kept.push((wire.from, wire.to));
        }
    }
    let mut ranks = vec![0_usize; count];
    // No path is longer than the blocks it passes, so this settles.
    for _ in 0..count {
        let mut settled = true;
        for &(from, to) in &kept {
            if ranks[to] <= ranks[from] {
                ranks[to] = ranks[from] + 1;
                settled = false;
            }
        }
        if settled {
            break;
        }
    }
    // A value that nothing feeds stands beside its first reader, so its wire is short.
    for at in 0..count {
        if sources[at] == 0 && !picture.blocks[at].kind.remembers() && picture.blocks[at].kind != Kind::Clock {
            let first = kept.iter().filter(|(from, _)| *from == at).map(|(_, to)| ranks[*to]).min();
            if let Some(first) = first {
                ranks[at] = ranks[at].max(first.saturating_sub(1));
            }
        }
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::Block;
    use calc_skin::grid::{Area, Key};

    fn picture(kinds: &[Kind], wires: &[(usize, usize, Into)]) -> Picture {
        Picture {
            blocks: (1..).zip(kinds).map(|(row, &kind)| {
                let at = Key(0, 0, row, 1);
                Block::new(kind, Area(at, at))
            }).collect(),
            wires: wires.iter().map(|&(from, to, into)| Wire { from, to, into, dynamic: false, step: None }).collect(),
            ..Picture::default()
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn wires_run_to_the_right_and_only_a_loop_runs_back() {
        // Level drains by a rate, and what drains is taken from the level with the next tick.
        let tank = picture(&[Kind::Stock, Kind::Value, Kind::Formula], &[(0, 2, Into::Formula), (1, 2, Into::Formula), (2, 0, Into::Next)]);
        let drawn = layout(&tank, &BTreeMap::new());
        assert!(drawn.places[2].x > drawn.places[0].x && drawn.places[1].x == drawn.places[0].x);
        assert_eq!(drawn.wires.iter().map(|wire| wire.back).collect::<Vec<_>>(), [false, false, true]);
        assert!(drawn.height > drawn.places[2].y + drawn.places[2].height);
        // Two blocks of one column never overlap.
        assert!((drawn.places[0].y - drawn.places[1].y).abs() >= 58.0 + GAP_Y);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_circle_within_one_calculation_is_cut_once_and_a_moved_block_keeps_its_place() {
        let circle = picture(&[Kind::Formula, Kind::Formula, Kind::Formula], &[(0, 1, Into::Formula), (1, 2, Into::Formula), (2, 0, Into::Formula)]);
        let drawn = layout(&circle, &BTreeMap::new());
        assert_eq!(drawn.wires.iter().filter(|wire| wire.back).count(), 1);
        let moved = layout(&circle, &BTreeMap::from([(1, (900.0, 40.0))]));
        assert_eq!((moved.places[1].x, moved.places[1].y), (900.0, 40.0));
        assert_eq!(moved.places[0], drawn.places[0]);
        assert!(moved.width > 900.0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn blocks_of_a_column_never_overlap_in_a_large_model() {
        let kinds: Vec<_> = (0..60).map(|at| if at % 7 == 0 { Kind::Stock } else { Kind::Formula }).collect();
        let wires: Vec<_> = (0..60).flat_map(|at| [(at, (at * 7 + 3) % 60), (at, (at * 5 + 1) % 60)])
            .filter(|(from, to)| from != to)
            .map(|(from, to)| (from, to, if kinds[to] == Kind::Stock { Into::Next } else { Into::Formula })).collect();
        let drawn = layout(&picture(&kinds, &wires), &BTreeMap::new());
        for (at, a) in drawn.places.iter().enumerate() {
            for b in &drawn.places[at + 1..] {
                assert!(a.x != b.x || a.y + a.height <= b.y || b.y + b.height <= a.y, "{a:?} {b:?}");
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_part_of_its_own_stands_right_below_the_rest() {
        // A chain with two readers of its middle, and two blocks that only know each other.
        let drawn = layout(&picture(&[Kind::Formula; 8], &[
            (0, 1, Into::Formula), (1, 2, Into::Formula), (1, 3, Into::Formula), (1, 4, Into::Formula), (4, 5, Into::Formula), (6, 7, Into::Formula),
        ]), &BTreeMap::new());
        let mut bands: Vec<(f64, f64)> = drawn.places.iter().map(|place| (place.y, place.y + place.height)).collect();
        bands.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut reach = bands[0].1;
        for (top, bottom) in bands {
            assert!(top <= reach + GAP_Y + 1.0, "nothing stands between {reach} and {top}");
            reach = reach.max(bottom);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn blocks_that_nothing_joins_stand_in_rows_below_the_rest() {
        let book = picture(&[Kind::Sheet; 40], &[(3, 7, Into::Formula)]);
        let drawn = layout(&book, &BTreeMap::new());
        assert!(drawn.places[7].x > drawn.places[3].x && drawn.wires.len() == 1);
        let below = drawn.places[3].y + drawn.places[3].height;
        assert!(drawn.places.iter().enumerate().all(|(at, place)| at == 3 || at == 7 || place.y > below));
        assert!(drawn.height < 700.0, "{}", drawn.height);
        assert_eq!(drawn.places.iter().map(|place| (place.x as i64, place.y as i64)).collect::<std::collections::BTreeSet<_>>().len(), 40);
    }
}
