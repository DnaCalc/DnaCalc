//! The order in which Excel's FORECAST.ETS puts readings with equal times.
//!
//! The order of equal items shows in the last bits of their sum. Excel's is that of `qsort` in
//! Microsoft's C library, whose method is published: a quicksort that hands runs of up to eight
//! items to a selection sort. A timeline already in order is left as it is.

/// Runs of up to this many items go to the selection sort.
const SHORT_RUN: usize = 8;

/// Sorts `items` as Microsoft's C library does, unless they are in order. `above` says whether the
/// first of two items belongs after the second.
pub(super) fn sort<T>(items: &mut [T], above: impl Fn(&T, &T) -> bool) {
    if items.windows(2).any(|pair| above(&pair[0], &pair[1])) {
        quicksort(items, &above);
    }
}

/// The shorter part is sorted by recursion and the longer one in the loop, so the depth stays small.
fn quicksort<T>(mut items: &mut [T], above: &impl Fn(&T, &T) -> bool) {
    while items.len() > SHORT_RUN {
        let (low, high) = partition(items, above);
        let (before, after) = items.split_at_mut(low);
        let before = &mut before[..=high];
        let (short, long) = if before.len() < after.len() { (before, after) } else { (after, before) };
        quicksort(short, above);
        items = long;
    }
    selection_sort(items, above);
}

/// Parts the items around a pivot: those up to `high` and those from `low` on are still to be sorted.
fn partition<T>(items: &mut [T], above: &impl Fn(&T, &T) -> bool) -> (usize, usize) {
    let end = items.len() - 1;
    let mut pivot = items.len() / 2;
    for (first, second) in [(0, pivot), (0, end), (pivot, end)] {
        if above(&items[first], &items[second]) {
            items.swap(first, second);
        }
    }
    let equals = |a: &T, b: &T| !above(a, b) && !above(b, a);
    let (mut low, mut high) = (0, end);
    loop {
        // Up to the next item above the pivot, past the pivot itself.
        low += 1;
        while low <= end && (low == pivot || !above(&items[low], &items[pivot])) {
            low += 1;
        }
        // Down to the next item not above it, at the pivot at the latest.
        high -= 1;
        while high > pivot && above(&items[high], &items[pivot]) {
            high -= 1;
        }
        if high < low {
            break;
        }
        items.swap(low, high);
        if pivot == high {
            pivot = low;
        }
    }
    // Items equal to the pivot beside it are in their places.
    high += 1;
    if pivot < high {
        high -= 1;
        while high > pivot && equals(&items[high], &items[pivot]) {
            high -= 1;
        }
    }
    if pivot >= high {
        high -= 1;
        while high > 0 && equals(&items[high], &items[pivot]) {
            high -= 1;
        }
    }
    (low, high)
}

/// The first of the largest items changes places with the last one, then the same without the last.
fn selection_sort<T>(items: &mut [T], above: &impl Fn(&T, &T) -> bool) {
    for last in (1..items.len()).rev() {
        let largest = (1..=last).fold(0, |largest, i| if above(&items[i], &items[largest]) { i } else { largest });
        items.swap(largest, last);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The places, from 1, of the items after sorting.
    fn order(times: &[u32]) -> Vec<usize> {
        let mut items: Vec<_> = times.iter().copied().zip(1..).collect();
        sort(&mut items, |a, b| a.0 > b.0);
        assert!(items.is_sorted_by_key(|item| item.0));
        items.into_iter().map(|item| item.1).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn equal_items_move_as_in_the_c_library() {
        assert_eq!(order(&[1, 1, 1, 2, 3]), [1, 2, 3, 4, 5]);
        assert_eq!(order(&[3, 2, 1, 1, 1]), [4, 3, 5, 2, 1]);
        assert_eq!(order(&[2, 3, 1, 1, 1, 1, 4, 1, 1]), [5, 8, 3, 4, 9, 6, 1, 2, 7]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn long_and_patterned_runs_are_sorted() {
        let mut state = 1_u32;
        for length in 0..300 {
            let mut random = |most: u32| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 16) % most
            };
            order(&(0..length).map(|_| random(5)).collect::<Vec<_>>());
            order(&(0..length).map(|_| random(1000)).collect::<Vec<_>>());
            order(&(0..length).rev().collect::<Vec<_>>());
            order(&(0..length).map(|i| i.min(length - i)).collect::<Vec<_>>());
        }
    }
}
