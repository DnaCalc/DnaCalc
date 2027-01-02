//! The application icons' SVG masters (`apps/dna-strand/icons`, dc-9oe02; STRAND.md 4.1) draw only
//! Strand colours, and each hand-hinted small form draws its master's blocks in the master's colours.
//! `make-icons.py` renders them; these tests keep them tied to palette.rs.
use dna_strand::palette::{
    AMBER_HEX, CHARCOAL_HEX, FOREST_HEX, GREEN_500_HEX, MIST_HEX, PETROL_800_HEX, PETROL_900_HEX,
    PETROL_950_HEX, RED_HEX, SAGE_HEX, SIGNAL_HEX, TEAL_400_HEX, TEAL_600_HEX,
};

/// Each application's master and its hinted forms.
const ICONS: [(&str, [(&str, &str); 3]); 2] = [
    (
        "dna-calc",
        [
            ("dna-calc.svg", include_str!("../icons/dna-calc.svg")),
            ("dna-calc-20.svg", include_str!("../icons/dna-calc-20.svg")),
            ("dna-calc-24.svg", include_str!("../icons/dna-calc-24.svg")),
        ],
    ),
    (
        "formula-explorer",
        [
            (
                "formula-explorer.svg",
                include_str!("../icons/formula-explorer.svg"),
            ),
            (
                "formula-explorer-20.svg",
                include_str!("../icons/formula-explorer-20.svg"),
            ),
            (
                "formula-explorer-24.svg",
                include_str!("../icons/formula-explorer-24.svg"),
            ),
        ],
    ),
];

/// The fills of an SVG's elements, in drawing order, upper case.
fn fills(svg: &str) -> Vec<String> {
    svg.split("fill=\"")
        .skip(1)
        .map(|rest| rest[..rest.find('"').expect("a closed fill")].to_ascii_uppercase())
        .collect()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_icon_masters_draw_only_palette_colours() {
    let palette = [
        PETROL_800_HEX,
        PETROL_900_HEX,
        PETROL_950_HEX,
        TEAL_600_HEX,
        TEAL_400_HEX,
        AMBER_HEX,
        GREEN_500_HEX,
        SAGE_HEX,
        FOREST_HEX,
        SIGNAL_HEX,
        RED_HEX,
        CHARCOAL_HEX,
        MIST_HEX,
    ];
    for (_, forms) in ICONS {
        for (name, svg) in forms {
            let fills = fills(svg);
            assert!(
                fills.len() >= 4,
                "{name}: a tile and its blocks, found {fills:?}"
            );
            for fill in &fills {
                assert!(
                    palette.contains(&fill.as_str()),
                    "{name}: {fill} is not a palette.rs colour"
                );
            }
            // The amber block is the family's mark; red and signal are never branding (STRAND.md 2).
            assert!(
                fills.iter().any(|f| f == AMBER_HEX),
                "{name}: no amber block"
            );
            assert!(
                !fills.iter().any(|f| f == RED_HEX || f == SIGNAL_HEX),
                "{name}: {fills:?}"
            );
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn each_hinted_form_draws_its_masters_blocks_in_the_same_colours() {
    for (app, [(_, master), hinted @ ..]) in ICONS {
        let want = fills(master);
        for (name, svg) in hinted {
            assert_eq!(fills(svg), want, "{name} against {app}.svg");
        }
    }
    // The two applications differ in their tile, so they tell apart on one taskbar.
    assert_ne!(fills(ICONS[0].1[0].1)[0], fills(ICONS[1].1[0].1)[0]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_name_has_one_strand_colour_and_takes_the_other_from_the_text() {
    assert_eq!(fills(dna_strand::NAME_SVG), [TEAL_400_HEX, "CURRENTCOLOR"]);
    assert!(dna_strand::NAME_SVG.contains(r#"class="dna-name-dna""#));
}
