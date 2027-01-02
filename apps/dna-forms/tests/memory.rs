//! Forms that go leave no memory behind. A program with a ribbon builds one again for many of a person's steps.

use dna_forms::{Arrow, Board, Captions, Choose, Control, Form, Kind, Look, Place, measure_as_windows};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

struct Counted;
static HELD: AtomicIsize = AtomicIsize::new(0);

// SAFETY: every call goes on to the system's allocator with the same arguments.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HELD.fetch_add(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static COUNTED: Counted = Counted;

fn form(kind: &Kind, title: &str) -> Form {
    let place = |y| Place { x: 6.0, y, w: 120.0, h: 30.0 };
    let controls = (0..4).map(|at| Control { caption: "Part".into(), ..Control::new(format!("part{at}"), kind.clone(), place(6.0 + 32.0 * f64::from(at))) });
    Form { title: title.into(), width: 140.0, height: 140.0, controls: controls.collect() }
}

/// Native-only: it counts the memory of this program.
#[test]
fn a_form_built_again_or_closed_leaves_nothing() {
    measure_as_windows().unwrap();
    let kinds = [
        Kind::Label { wrap: false },
        Kind::Group,
        Kind::Text { lines: true, secret: false, locked: false, most: 0 },
        Kind::Reference { folded: false },
        Kind::Check,
        Kind::Choice { group: "one".into() },
        Kind::Button { default: false },
        Kind::Toggle,
        Kind::List { columns: vec![], choose: Choose::One, marks: false },
        Kind::Palette { columns: 8, automatic: "Automatic".into(), automatic_color: 0, none: String::new(), more: "More".into(), drop: false },
        Kind::Drop,
        Kind::Combo,
        Kind::Spin,
        Kind::Tabs,
        Kind::RibbonButton { large: false, arrow: Arrow::None },
        Kind::RibbonGroup,
        Kind::Menu,
        Kind::Gallery { columns: 2, width: 20.0, height: 20.0, captions: Captions::None },
        Kind::Tree { checks: false },
        Kind::SheetTabs { add: None, moves: false },
        Kind::Slider { least: 0.0, middle: 1.0, most: 2.0 },
    ];
    let mut kept = Vec::new();
    // The first pass fills what the library keeps for all forms.
    for (pass, kind) in [0, 1].into_iter().flat_map(|pass| kinds.iter().map(move |kind| (pass, kind))) {
        let mut board = Board::open(&form(kind, "0"), Look::default()).unwrap();
        let mut after = [0; 2];
        for (half, held) in after.iter_mut().enumerate() {
            for round in 0..12 {
                board.update(&form(kind, &format!("{half}{round}")), Look::default()).unwrap();
                board.scene().unwrap();
            }
            *held = HELD.load(Ordering::Relaxed);
        }
        let rebuilt = (after[1] - after[0]) / 12;
        for held in &mut after {
            for _ in 0..12 {
                drop(Board::open(&form(kind, "closed"), Look::default()).unwrap());
            }
            *held = HELD.load(Ordering::Relaxed);
        }
        let closed = (after[1] - after[0]) / 12;
        if pass == 1 && (rebuilt > 300 || closed > 300) {
            kept.push(format!("{kind:?}: {rebuilt} bytes when it is built again, {closed} when it is closed"));
        }
    }
    assert!(kept.is_empty(), "{}", kept.join("\n"));
}
