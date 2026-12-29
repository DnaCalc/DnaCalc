//! The text of a cell address and of the worksheet name before it.

/// A column's letters: 1 is `A`, 26 `Z`, 27 `AA`.
pub fn column_letters(mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        let digit = (column - 1) % 26;
        letters.push(char::from(b'A' + digit as u8));
        column = (column - 1) / 26;
    }
    letters.iter().rev().collect()
}

/// One A1 cell address, optionally anchored with `$`, inside Excel's grid.
pub fn parse_address(text: &str) -> Option<(u32, u32)> {
    let text = text.trim();
    let text = text.strip_prefix('$').unwrap_or(text);
    let split = text.find(|c: char| !c.is_ascii_alphabetic())?;
    let (letters, rest) = text.split_at(split);
    let digits = rest.strip_prefix('$').unwrap_or(rest);
    if letters.is_empty()
        || letters.len() > 3
        || digits.is_empty()
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let column = letters.bytes().fold(0u32, |n, b| {
        n * 26 + u32::from(b.to_ascii_uppercase() - b'A' + 1)
    });
    let row: u32 = digits.parse().ok()?;
    ((1..=1_048_576).contains(&row) && (1..=16_384).contains(&column)).then_some((row, column))
}

/// A sheet name as reference text: as it is when it is a plain name (a letter or `_`, then
/// letters, digits, `_` and `.`) that cannot be read as a cell (`A1`, `R1C1`, `R`, `C`), and
/// otherwise in single quotes with each quote doubled (`'Q2 Data'`, `'It''s'`). Quoting a name
/// that does not need it is still valid reference text, so the test errs toward quoting.
pub fn quoted_sheet(name: &str) -> String {
    let mut chars = name.chars();
    let plain = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    let upper = name.to_ascii_uppercase();
    // A cell of the grid: one to three column letters up to XFD, then a row from 1 to 1048576.
    let cell_like = |text: &str| {
        let letters = text.trim_end_matches(|c: char| c.is_ascii_digit());
        let digits = &text[letters.len()..];
        // At most three letters are folded, so the column number cannot overflow.
        let column = (1..=3)
            .contains(&letters.len())
            .then(|| {
                letters.bytes().try_fold(0u32, |n, b| {
                    b.is_ascii_uppercase()
                        .then(|| n * 26 + u32::from(b - b'A' + 1))
                })
            })
            .flatten()
            .filter(|&n| (1..=16_384).contains(&n));
        let row = digits
            .parse::<u32>()
            .ok()
            .filter(|r| (1..=1_048_576).contains(r));
        column.is_some() && row.is_some()
    };
    let r1c1_like = upper == "R"
        || upper == "C"
        || upper
            .strip_prefix('R')
            .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == 'C'));
    if plain && !cell_like(&upper) && !r1c1_like {
        name.to_owned()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}
