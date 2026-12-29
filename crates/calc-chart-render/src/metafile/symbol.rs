//! Text of fonts that have their own letters: Symbol, whose places Unicode has elsewhere, and MathType's MT Extra. The
//! pieces of tall brackets are drawn as outlines, because another font's pieces don't meet.

/// What one place of the Symbol font shows.
pub(super) enum Shown {
    Letter(char),
    /// A closed outline in thousandths of the font's size, `y` up from the line.
    Piece(&'static [(f64, f64)]),
}

/// Symbol from 0x21 on, as Unicode; a space for a place without a letter and for a piece.
const LOW: &str = "!∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_\u{203E}αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
/// From 0xA0 on.
const HIGH: &str = "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊⟨®©™∑           ⟩∫";

// The boxes of Adobe's Symbol: a stem runs past the piece's ends, so that one meets the next.
const PAREN_LEFT_TOP: &[(f64, f64)] = &[(24., -293.), (24., 250.), (45., 440.), (105., 620.), (215., 780.), (436., 926.), (436., 890.), (270., 740.), (175., 590.), (125., 430.), (108., 250.), (108., -293.)];
const PAREN_LEFT_STEM: &[(f64, f64)] = &[(24., -85.), (108., -85.), (108., 925.), (24., 925.)];
const PAREN_LEFT_BOTTOM: &[(f64, f64)] = &[(24., 926.), (24., 383.), (45., 193.), (105., 13.), (215., -147.), (436., -293.), (436., -257.), (270., -107.), (175., 43.), (125., 203.), (108., 383.), (108., 926.)];
const PAREN_RIGHT_TOP: &[(f64, f64)] = &[(466., -293.), (466., 250.), (445., 440.), (385., 620.), (275., 780.), (54., 926.), (54., 890.), (220., 740.), (315., 590.), (365., 430.), (382., 250.), (382., -293.)];
const PAREN_RIGHT_STEM: &[(f64, f64)] = &[(382., -85.), (466., -85.), (466., 925.), (382., 925.)];
const PAREN_RIGHT_BOTTOM: &[(f64, f64)] = &[(466., 926.), (466., 383.), (445., 193.), (385., 13.), (275., -147.), (54., -293.), (54., -257.), (220., -107.), (315., 43.), (365., 203.), (382., 383.), (382., 926.)];
const BRACKET_LEFT_TOP: &[(f64, f64)] = &[(0., -80.), (0., 926.), (349., 926.), (349., 860.), (77., 860.), (77., -80.)];
const BRACKET_LEFT_STEM: &[(f64, f64)] = &[(0., -80.), (77., -80.), (77., 926.), (0., 926.)];
const BRACKET_LEFT_BOTTOM: &[(f64, f64)] = &[(0., 926.), (0., -80.), (349., -80.), (349., -14.), (77., -14.), (77., 926.)];
const BRACKET_RIGHT_TOP: &[(f64, f64)] = &[(371., -80.), (371., 926.), (22., 926.), (22., 860.), (294., 860.), (294., -80.)];
const BRACKET_RIGHT_STEM: &[(f64, f64)] = &[(294., -80.), (371., -80.), (371., 926.), (294., 926.)];
const BRACKET_RIGHT_BOTTOM: &[(f64, f64)] = &[(371., 926.), (371., -80.), (22., -80.), (22., -14.), (294., -14.), (294., 926.)];
const BRACE_LEFT_TOP: &[(f64, f64)] = &[(209., -85.), (209., 600.), (228., 740.), (290., 850.), (445., 925.), (445., 895.), (340., 820.), (295., 720.), (284., 600.), (284., -85.)];
const BRACE_LEFT_MIDDLE: &[(f64, f64)] = &[(209., -85.), (209., 230.), (180., 330.), (120., 390.), (20., 425.), (120., 460.), (180., 520.), (209., 620.), (209., 935.), (284., 935.), (284., 620.), (262., 520.), (205., 450.), (150., 425.), (205., 400.), (262., 330.), (284., 230.), (284., -85.)];
const BRACE_LEFT_BOTTOM: &[(f64, f64)] = &[(209., 935.), (209., 250.), (228., 110.), (290., 0.), (445., -75.), (445., -45.), (340., 30.), (295., 130.), (284., 250.), (284., 935.)];
const BRACE_STEM: &[(f64, f64)] = &[(209., -85.), (284., -85.), (284., 935.), (209., 935.)];
const BRACE_RIGHT_TOP: &[(f64, f64)] = &[(284., -85.), (284., 600.), (265., 740.), (203., 850.), (48., 925.), (48., 895.), (153., 820.), (198., 720.), (209., 600.), (209., -85.)];
const BRACE_RIGHT_MIDDLE: &[(f64, f64)] = &[(284., -85.), (284., 230.), (313., 330.), (373., 390.), (473., 425.), (373., 460.), (313., 520.), (284., 620.), (284., 935.), (209., 935.), (209., 620.), (231., 520.), (288., 450.), (343., 425.), (288., 400.), (231., 330.), (209., 230.), (209., -85.)];
const BRACE_RIGHT_BOTTOM: &[(f64, f64)] = &[(284., 935.), (284., 250.), (265., 110.), (203., 0.), (48., -75.), (48., -45.), (153., 30.), (198., 130.), (209., 250.), (209., 935.)];
const INTEGRAL_TOP: &[(f64, f64)] = &[(308., -88.), (308., 600.), (330., 780.), (400., 890.), (510., 920.), (620., 905.), (675., 840.), (660., 780.), (600., 765.), (560., 800.), (520., 865.), (450., 850.), (400., 760.), (378., 600.), (378., -88.)];
const INTEGRAL_STEM: &[(f64, f64)] = &[(308., -88.), (378., -88.), (378., 975.), (308., 975.)];
const INTEGRAL_BOTTOM: &[(f64, f64)] = &[(378., 921.), (378., 233.), (356., 53.), (286., -57.), (176., -87.), (66., -72.), (11., -7.), (26., 53.), (86., 68.), (126., 33.), (166., -32.), (236., -17.), (286., 73.), (308., 233.), (308., 921.)];

/// The place `code` (0x20 to 0xFF, or the same in Windows' private range from 0xF000 on) of the font Symbol.
pub(super) fn symbol(code: u32) -> Option<Shown> {
    let code = if (0xF000..0xF100).contains(&code) { code - 0xF000 } else { code };
    let place = |table: &str, first: u32| table.chars().nth((code - first) as usize).filter(|c| *c != ' ').map(Shown::Letter);
    Some(Shown::Piece(match code {
        0x20 => return Some(Shown::Letter(' ')),
        0xE6 => PAREN_LEFT_TOP,
        0xE7 => PAREN_LEFT_STEM,
        0xE8 => PAREN_LEFT_BOTTOM,
        0xE9 => BRACKET_LEFT_TOP,
        0xEA => BRACKET_LEFT_STEM,
        0xEB => BRACKET_LEFT_BOTTOM,
        0xEC => BRACE_LEFT_TOP,
        0xED => BRACE_LEFT_MIDDLE,
        0xEE => BRACE_LEFT_BOTTOM,
        0xEF => BRACE_STEM,
        0xF3 => INTEGRAL_TOP,
        0xF4 => INTEGRAL_STEM,
        0xF5 => INTEGRAL_BOTTOM,
        0xF6 => PAREN_RIGHT_TOP,
        0xF7 => PAREN_RIGHT_STEM,
        0xF8 => PAREN_RIGHT_BOTTOM,
        0xF9 => BRACKET_RIGHT_TOP,
        0xFA => BRACKET_RIGHT_STEM,
        0xFB => BRACKET_RIGHT_BOTTOM,
        0xFC => BRACE_RIGHT_TOP,
        0xFD => BRACE_RIGHT_MIDDLE,
        0xFE => BRACE_RIGHT_BOTTOM,
        0x21..=0x7E => return place(LOW, 0x21),
        0xA0..=0xF2 => return place(HIGH, 0xA0),
        _ => return None,
    }))
}

/// The pieces of a tall left brace in Fences, a font of old MathType versions: R above, S in the middle, T below, and a
/// bar between them, each about half as high as Symbol's and standing on the line. The font's other letters give `None`.
pub(super) fn fences(code: u32) -> Option<Vec<(f64, f64)>> {
    let piece = match char::from_u32(code)? {
        'R' => BRACE_LEFT_TOP,
        'S' => BRACE_LEFT_MIDDLE,
        'T' => BRACE_LEFT_BOTTOM,
        '|' => BRACE_STEM,
        _ => return None,
    };
    Some(piece.iter().map(|(x, y)| (x * 0.49, (y + 85.) * 0.49)).collect())
}

/// The letters of MathType's font MT Extra that its equations use most. The others give `None`.
pub(super) fn mt_extra(code: u32) -> Option<char> {
    let code = if (0xF000..0xF100).contains(&code) { code - 0xF000 } else { code };
    Some(match code {
        0x20 => ' ',
        0x68 => 'ℏ',
        0x6C => 'ℓ',
        0x4B => '…',
        0x4C => '⋯',
        0x4D => '⋮',
        0x4E => '⋰',
        0x4F => '⋱',
        0x6F => '∘',
        0x72 => '→',
        _ => return None,
    })
}

#[cfg(test)]
#[test]
fn dc_zjsg_11_symbols_letters_stand_at_their_places() {
    let letter = |code| match symbol(code) {
        Some(Shown::Letter(c)) => c,
        _ => panic!("{code:#x}"),
    };
    let checks = [(0x21, '!'), (0x40, '≅'), (0x41, 'Α'), (0x47, 'Γ'), (0x51, 'Θ'), (0x5A, 'Ζ'), (0x5C, '∴'), (0x61, 'α'), (0x65, 'ε'), (0x70, 'π'), (0x71, 'θ'), (0x7E, '∼'),
        (0xA3, '≤'), (0xA5, '∞'), (0xAE, '→'), (0xB1, '±'), (0xB4, '×'), (0xB6, '∂'), (0xB9, '≠'), (0xC0, 'ℵ'), (0xC5, '⊕'), (0xCE, '∈'), (0xD1, '∇'),
        (0xD5, '∏'), (0xD6, '√'), (0xDE, '⇒'), (0xE1, '⟨'), (0xE5, '∑'), (0xF1, '⟩'), (0xF2, '∫'), (0xF061, 'α')];
    for (code, expected) in checks {
        assert_eq!(letter(code), expected, "{code:#x}");
    }
    assert!(matches!(symbol(0xE6), Some(Shown::Piece(_))) && symbol(0x7F).is_none() && symbol(0xFFFF).is_none());
}
