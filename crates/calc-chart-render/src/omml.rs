//! An equation's OMML (Office Math Markup, ECMA-376 Part 1 22.1) as MathML Core the page lays out (dc-zjsg.11). The
//! common subset converts: runs, fractions, scripts, radicals, n-ary operators, delimiters, matrices, functions,
//! accents, bars, limits, group characters and equation arrays. Any other element leaves the whole equation
//! unconverted (`None`), and its line of text shows instead: an equation is never drawn half-done.

use calc_host::DrawingNode;
use std::fmt::Write as _;

/// How an equation with a line to itself is aligned, as a paragraph's `algn`. A bare `m:oMath` that is alone in its
/// paragraph stands in the middle: Excel makes it an `m:oMathPara` when it opens the file.
pub(crate) fn alignment(math: &DrawingNode) -> &'static str {
    let jc = || math.child("oMathParaPr").and_then(|p| p.child("jc")).and_then(|j| j.attribute("m:val"));
    match jc() {
        Some("left") => "l",
        Some("right") => "r",
        _ => "ctr",
    }
}

/// The equation's MathML: one `math` element for each `m:oMath`, one under another. The class marks those of a line of
/// their own (`alone` in its paragraph, or an `m:oMathPara`), which are drawn larger than one among words. `None` when
/// anything is outside the subset.
pub(crate) fn convert(math: &DrawingNode, alone: bool) -> Option<String> {
    let maths = match math.local.as_str() {
        "oMathPara" => math.children.iter().filter(|c| c.local == "oMath").collect::<Vec<_>>(),
        "oMath" => vec![math],
        _ => return None,
    };
    let class = if alone || math.local == "oMathPara" { " class=\"dna-math-line\"" } else { "" };
    if maths.is_empty() || math.children.iter().any(|c| !matches!(c.local.as_str(), "oMath" | "oMathParaPr")) && math.local == "oMathPara" {
        return None;
    }
    let mut markup = String::new();
    for (index, m) in maths.into_iter().enumerate() {
        let _ = write!(markup, "{}<math{class}>{}</math>", if index > 0 { "<br>" } else { "" }, row(&m.children)?);
    }
    Some(markup)
}

/// `c` as the bold letter of mathematics, upright or slanted: browsers leave out `mathvariant="bold"`.
fn bold(c: char, slanted: bool) -> char {
    let plain = match c {
        '\u{210E}' => 'h',
        '\u{1D434}'..='\u{1D44D}' => char::from(b'A' + (u32::from(c) - 0x1D434) as u8),
        '\u{1D44E}'..='\u{1D467}' => char::from(b'a' + (u32::from(c) - 0x1D44E) as u8),
        c => c,
    };
    let at = |first: u32, from: char| char::from_u32(first + u32::from(plain) - u32::from(from)).unwrap_or(c);
    match plain {
        'A'..='Z' => at(if slanted { 0x1D468 } else { 0x1D400 }, 'A'),
        'a'..='z' => at(if slanted { 0x1D482 } else { 0x1D41A }, 'a'),
        'Α'..='Ρ' | 'Σ'..='Ω' => at(if slanted { 0x1D71C } else { 0x1D6A8 }, 'Α'),
        'α'..='ω' => at(if slanted { 0x1D736 } else { 0x1D6C2 }, 'α'),
        '0'..='9' => at(0x1D7CE, '0'),
        _ => c,
    }
}

/// Elements that only carry properties: skipped where they appear among arguments.
fn properties(local: &str) -> bool {
    local.ends_with("Pr") || local == "rPr"
}

/// A sequence of OMML objects as an `mrow`.
fn row(children: &[DrawingNode]) -> Option<String> {
    let mut out = String::from("<mrow>");
    for child in children.iter().filter(|c| !properties(&c.local)) {
        out.push_str(&object(child)?);
    }
    out.push_str("</mrow>");
    Some(out)
}

/// An argument element (`m:e`, `m:num`, `m:sub`, ...) as an `mrow`; an absent one is an empty row.
fn arg(parent: &DrawingNode, local: &str) -> Option<String> {
    match parent.child(local) {
        Some(a) => row(&a.children),
        None => Some("<mrow></mrow>".into()),
    }
}

/// An argument in small letters: a script or a limit. Its operators have no room beside them, as in `i=1` under a sum.
fn small(parent: &DrawingNode, local: &str) -> Option<String> {
    Some(arg(parent, local)?.replace("<mo>", "<mo lspace=\"0\" rspace=\"0\">"))
}

/// The parts of one line of an equation array: a `&` in its text says where the lines are aligned and is not shown.
fn aligned(line: &DrawingNode) -> Option<Vec<String>> {
    let mut parts = vec![String::new()];
    for child in line.children.iter().filter(|c| !properties(&c.local)) {
        let markup = object(child)?;
        let mut pieces = if child.local == "r" { markup.split("<mo>&amp;</mo>").collect() } else { vec![markup.as_str()] }.into_iter();
        parts.last_mut()?.extend(pieces.next());
        parts.extend(pieces.map(str::to_owned));
    }
    Some(parts)
}

/// The property `name` of the `pr` element(s) of `parent` (a run has both `a:rPr` and `m:rPr`, local names alike).
fn property<'a>(parent: &'a DrawingNode, pr: &str, name: &str) -> Option<&'a DrawingNode> {
    parent.children.iter().filter(|c| c.local == pr).find_map(|p| p.child(name))
}

fn val<'a>(parent: &'a DrawingNode, pr: &str, name: &str) -> Option<&'a str> {
    property(parent, pr, name).and_then(|c| c.attribute("m:val"))
}

/// An on/off property (`m:degHide`, `m:subHide`): present without a value, or `1`/`on`/`true`.
fn on(parent: &DrawingNode, pr: &str, name: &str) -> bool {
    property(parent, pr, name).is_some_and(|c| c.attribute("m:val").is_none_or(|v| matches!(v, "1" | "on" | "true")))
}

fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

fn mo(text: &str) -> String {
    format!("<mo>{}</mo>", escape(text))
}

/// The spacing form of a combining accent OMML stores (`m:acc m:chr`), which MathML draws over its base.
fn spacing_accent(c: &str) -> &str {
    match c {
        "\u{0300}" => "`",
        "\u{0301}" => "\u{00B4}",
        "\u{0302}" => "\u{02C6}",
        "\u{0303}" => "\u{02DC}",
        "\u{0304}" | "\u{0305}" => "\u{00AF}",
        "\u{0306}" => "\u{02D8}",
        "\u{0307}" => "\u{02D9}",
        "\u{0308}" => "\u{00A8}",
        "\u{030C}" => "\u{02C7}",
        "\u{20D6}" => "\u{2190}",
        "\u{20D7}" => "\u{2192}",
        "\u{20E1}" => "\u{2194}",
        other => other,
    }
}

/// A run's text as tokens: digits (with a point or comma between them) as `mn`, letters as `mi` (each its own, italic, as
/// math draws variables; a plain run's letters together, upright), everything else as `mo`. The spaces that a person typed are shown.
fn run(r: &DrawingNode) -> Option<String> {
    let text: String = r.children.iter().filter(|c| c.local == "t").map(|t| t.text.as_str()).collect();
    let style = val(r, "rPr", "sty");
    let normal = property(r, "rPr", "nor").is_some();
    if normal {
        return Some(format!("<mtext>{}</mtext>", escape(&text)));
    }
    let upright = matches!(style, Some("p" | "b"));
    let heavy = |text: &[char]| -> String {
        text.iter().map(|&c| if matches!(style, Some("b" | "bi")) { bold(c, style == Some("bi")) } else { c }).collect()
    };
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || matches!(chars[i], '.' | ',') && chars.get(i + 1).is_some_and(char::is_ascii_digit)) {
                i += 1;
            }
            let _ = write!(out, "<mn>{}</mn>", heavy(&chars[start..i]));
            continue;
        }
        if c.is_alphabetic() {
            let start = i;
            if upright {
                while i < chars.len() && chars[i].is_alphabetic() {
                    i += 1;
                }
            } else {
                i += 1;
            }
            // One upright letter needs saying so; a word of several is upright already.
            let said = if upright && i == start + 1 { " mathvariant=\"normal\"" } else { "" };
            let _ = write!(out, "<mi{said}>{}</mi>", escape(&heavy(&chars[start..i])));
            continue;
        }
        i += 1;
        if c.is_whitespace() {
            out.push_str("<mspace width=\"0.25em\"></mspace>");
            continue;
        }
        // Not an operator, which would have room beside it.
        if c == '.' {
            out.push_str("<mi mathvariant=\"normal\">.</mi>");
            continue;
        }
        out.push_str(&mo(&c.to_string()));
    }
    Some(out)
}

/// The integral signs: their limits sit beside them unless the file says otherwise.
fn integral(chr: &str) -> bool {
    matches!(chr, "\u{222B}" | "\u{222C}" | "\u{222D}" | "\u{222E}" | "\u{222F}" | "\u{2230}" | "\u{2231}" | "\u{2232}" | "\u{2233}")
}

/// One OMML object; `None` for an element outside the subset.
fn object(node: &DrawingNode) -> Option<String> {
    Some(match node.local.as_str() {
        "r" => run(node)?,
        "f" => {
            let (num, den) = (arg(node, "num")?, arg(node, "den")?);
            match val(node, "fPr", "type") {
                Some("noBar") => format!("<mfrac linethickness=\"0\">{num}{den}</mfrac>"),
                Some("lin") | Some("skw") => format!("<mrow>{num}{}{den}</mrow>", mo("/")),
                _ => format!("<mfrac>{num}{den}</mfrac>"),
            }
        }
        "sSup" => format!("<msup>{}{}</msup>", arg(node, "e")?, small(node, "sup")?),
        "sSub" => format!("<msub>{}{}</msub>", arg(node, "e")?, small(node, "sub")?),
        "sSubSup" => format!("<msubsup>{}{}{}</msubsup>", arg(node, "e")?, small(node, "sub")?, small(node, "sup")?),
        "sPre" => format!("<mmultiscripts>{}<mprescripts/>{}{}</mmultiscripts>", arg(node, "e")?, small(node, "sub")?, small(node, "sup")?),
        "rad" => {
            let degree = node.child("deg").filter(|d| d.children.iter().any(|c| !properties(&c.local)));
            match degree {
                Some(d) if !on(node, "radPr", "degHide") => format!("<mroot>{}{}</mroot>", arg(node, "e")?, row(&d.children)?),
                _ => format!("<msqrt>{}</msqrt>", arg(node, "e")?),
            }
        }
        "nary" => {
            let chr = val(node, "naryPr", "chr").unwrap_or("\u{222B}");
            let beside = match val(node, "naryPr", "limLoc") {
                Some("subSup") => true,
                Some(_) => false,
                None => integral(chr),
            };
            let (sub, sup) = (!on(node, "naryPr", "subHide"), !on(node, "naryPr", "supHide"));
            let op = format!("<mo largeop=\"true\" movablelimits=\"false\">{}</mo>", escape(chr));
            let (sub_row, sup_row) = (small(node, "sub")?, small(node, "sup")?);
            let operator = match (beside, sub, sup) {
                (_, false, false) => op,
                (true, true, true) => format!("<msubsup>{op}{sub_row}{sup_row}</msubsup>"),
                (true, true, false) => format!("<msub>{op}{sub_row}</msub>"),
                (true, false, true) => format!("<msup>{op}{sup_row}</msup>"),
                (false, true, true) => format!("<munderover>{op}{sub_row}{sup_row}</munderover>"),
                (false, true, false) => format!("<munder>{op}{sub_row}</munder>"),
                (false, false, true) => format!("<mover>{op}{sup_row}</mover>"),
            };
            format!("<mrow>{operator}{}</mrow>", arg(node, "e")?)
        }
        "d" => {
            let begin = val(node, "dPr", "begChr").unwrap_or("(");
            let end = val(node, "dPr", "endChr").unwrap_or(")");
            let separator = val(node, "dPr", "sepChr").unwrap_or("|");
            // Around letters alone the brackets are plain ones: the one to grow by is drawn too wide in some fonts.
            let plain = node.children.iter().filter(|c| c.local == "e").flat_map(|e| &e.children).all(|c| c.local == "r" || properties(&c.local));
            let grows = if plain { " stretchy=\"false\"" } else { "" };
            let mut out = String::from("<mrow>");
            if !begin.is_empty() {
                let _ = write!(out, "<mo fence=\"true\"{grows}>{}</mo>", escape(begin));
            }
            for (i, e) in node.children.iter().filter(|c| c.local == "e").enumerate() {
                if i > 0 {
                    let _ = write!(out, "<mo separator=\"true\">{}</mo>", escape(separator));
                }
                out.push_str(&row(&e.children)?);
            }
            if !end.is_empty() {
                let _ = write!(out, "<mo fence=\"true\"{grows}>{}</mo>", escape(end));
            }
            out.push_str("</mrow>");
            out
        }
        "m" => {
            let mut out = String::from("<mtable>");
            for mr in node.children.iter().filter(|c| c.local == "mr") {
                out.push_str("<mtr>");
                for e in mr.children.iter().filter(|c| c.local == "e") {
                    let _ = write!(out, "<mtd>{}</mtd>", row(&e.children)?);
                }
                out.push_str("</mtr>");
            }
            out.push_str("</mtable>");
            out
        }
        // The parts of a line stand to the right and the left of each place of alignment in turn.
        "eqArr" => {
            let lines = node.children.iter().filter(|c| c.local == "e").map(aligned).collect::<Option<Vec<_>>>()?;
            let class = if lines.iter().any(|parts| parts.len() > 1) { " class=\"dna-math-aligned\"" } else { "" };
            let mut out = format!("<mtable{class}>");
            for parts in lines {
                out.push_str("<mtr>");
                for part in parts {
                    let _ = write!(out, "<mtd><mrow>{part}</mrow></mtd>");
                }
                out.push_str("</mtr>");
            }
            out.push_str("</mtable>");
            out
        }
        // `sin x` has a thin space, `sin(x)` none.
        "func" => {
            let brackets = node.child("e").and_then(|e| e.children.iter().find(|c| !properties(&c.local))).is_some_and(|first| first.local == "d");
            let space = if brackets { "" } else { "<mspace width=\"0.167em\"></mspace>" };
            format!("<mrow>{}<mo>\u{2061}</mo>{space}{}</mrow>", arg(node, "fName")?, arg(node, "e")?)
        }
        "acc" => {
            let chr = spacing_accent(val(node, "accPr", "chr").unwrap_or("\u{0302}"));
            // An arrow over a letter is a small one, which does not grow with it.
            let small = if matches!(chr, "\u{2190}" | "\u{2192}" | "\u{2194}") { " stretchy=\"false\" mathsize=\"60%\"" } else { "" };
            format!("<mover accent=\"true\">{}<mo{small}>{}</mo></mover>", arg(node, "e")?, escape(chr))
        }
        "bar" => match val(node, "barPr", "pos") {
            Some("top") => format!("<mover accent=\"true\">{}<mo>\u{203E}</mo></mover>", arg(node, "e")?),
            _ => format!("<munder accentunder=\"true\">{}<mo>_</mo></munder>", arg(node, "e")?),
        },
        "limLow" => format!("<munder>{}{}</munder>", arg(node, "e")?, small(node, "lim")?),
        "limUpp" => format!("<mover>{}{}</mover>", arg(node, "e")?, small(node, "lim")?),
        "groupChr" => {
            let chr = val(node, "groupChrPr", "chr").unwrap_or("\u{23DF}");
            match val(node, "groupChrPr", "pos") {
                Some("top") => format!("<mover>{}<mo>{}</mo></mover>", arg(node, "e")?, escape(chr)),
                _ => format!("<munder>{}<mo>{}</mo></munder>", arg(node, "e")?, escape(chr)),
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn n(local: &str, children: Vec<DrawingNode>) -> DrawingNode {
        DrawingNode { local: local.into(), children, ..Default::default() }
    }
    fn with(local: &str, attributes: &[(&str, &str)], children: Vec<DrawingNode>) -> DrawingNode {
        DrawingNode {
            local: local.into(),
            attributes: attributes.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect(),
            children,
            ..Default::default()
        }
    }
    fn r(text: &str) -> DrawingNode {
        n("r", vec![DrawingNode { local: "t".into(), text: text.into(), ..Default::default() }])
    }
    fn e(children: Vec<DrawingNode>) -> DrawingNode {
        n("e", children)
    }
    fn math(children: Vec<DrawingNode>) -> String {
        convert(&n("oMath", children), false).unwrap()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_11__runs_split_into_identifiers_numbers_and_operators() {
        assert_eq!(math(vec![r("x=12.5+ab")]), "<math><mrow><mi>x</mi><mo>=</mo><mn>12.5</mn><mo>+</mo><mi>a</mi><mi>b</mi></mrow></math>");
        assert_eq!(math(vec![r("0,5 a.b,c")]), "<math><mrow><mn>0,5</mn><mspace width=\"0.25em\"></mspace><mi>a</mi><mi mathvariant=\"normal\">.</mi><mi>b</mi><mo>,</mo><mi>c</mi></mrow></math>");
        let plain = with("r", &[], vec![n("rPr", vec![with("sty", &[("m:val", "p")], vec![])]), DrawingNode { local: "t".into(), text: "sin".into(), ..Default::default() }]);
        assert_eq!(math(vec![plain]), "<math><mrow><mi>sin</mi></mrow></math>");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_11__bold_letters_are_the_bold_letters_of_mathematics() {
        let of = |style: &str, text: &str| {
            let sty = n("rPr", vec![with("sty", &[("m:val", style)], vec![])]);
            math(vec![n("r", vec![sty, DrawingNode { local: "t".into(), text: text.into(), ..Default::default() }])])
        };
        assert_eq!(of("b", "x2"), "<math><mrow><mi mathvariant=\"normal\">\u{1D431}</mi><mn>\u{1D7D0}</mn></mrow></math>");
        assert_eq!(of("bi", "Aα"), "<math><mrow><mi>\u{1D468}</mi><mi>\u{1D736}</mi></mrow></math>");
        // Excel often stores the slanted letters themselves.
        assert_eq!(of("bi", "\u{1D44E}\u{210E}"), "<math><mrow><mi>\u{1D482}</mi><mi>\u{1D489}</mi></mrow></math>");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_11__the_subset_converts_to_mathml() {
        let frac = n("f", vec![n("num", vec![r("a")]), n("den", vec![r("b")])]);
        assert!(math(vec![frac]).contains("<mfrac><mrow><mi>a</mi></mrow><mrow><mi>b</mi></mrow></mfrac>"));
        let lin = n("f", vec![n("fPr", vec![with("type", &[("m:val", "lin")], vec![])]), n("num", vec![r("a")]), n("den", vec![r("b")])]);
        assert!(math(vec![lin]).contains("<mo>/</mo>"));
        let sup = n("sSup", vec![e(vec![r("x")]), n("sup", vec![r("2")])]);
        assert!(math(vec![sup]).contains("<msup><mrow><mi>x</mi></mrow><mrow><mn>2</mn></mrow></msup>"));
        let sqrt = n("rad", vec![n("radPr", vec![with("degHide", &[("m:val", "1")], vec![])]), n("deg", vec![]), e(vec![r("y")])]);
        assert!(math(vec![sqrt]).contains("<msqrt><mrow><mi>y</mi></mrow></msqrt>"));
        let cube = n("rad", vec![n("deg", vec![r("3")]), e(vec![r("y")])]);
        assert!(math(vec![cube]).contains("<mroot><mrow><mi>y</mi></mrow><mrow><mn>3</mn></mrow></mroot>"));
        // A sum's limits go under and over it, an integral's beside it.
        let sum = n("nary", vec![n("naryPr", vec![with("chr", &[("m:val", "\u{2211}")], vec![])]), n("sub", vec![r("i=1")]), n("sup", vec![r("n")]), e(vec![r("i")])]);
        assert!(math(vec![sum]).contains("<munderover><mo largeop=\"true\" movablelimits=\"false\">\u{2211}</mo>"));
        let int = n("nary", vec![n("sub", vec![r("0")]), n("sup", vec![r("1")]), e(vec![r("x")])]);
        assert!(math(vec![int]).contains("<msubsup><mo largeop=\"true\" movablelimits=\"false\">\u{222B}</mo>"));
        let brackets = n("d", vec![n("dPr", vec![with("begChr", &[("m:val", "[")], vec![]), with("endChr", &[("m:val", "")], vec![])]), e(vec![r("a")]), e(vec![r("b")])]);
        let d = math(vec![brackets]);
        assert!(d.contains("<mo fence=\"true\" stretchy=\"false\">[</mo>") && d.contains("<mo separator=\"true\">|</mo>") && d.matches("fence").count() == 1, "{d}");
        let matrix = n("m", vec![n("mr", vec![e(vec![r("1")]), e(vec![r("0")])]), n("mr", vec![e(vec![r("0")]), e(vec![r("1")])])]);
        assert_eq!(math(vec![matrix]).matches("<mtd>").count(), 4);
        let func = n("func", vec![n("fName", vec![r("f")]), e(vec![r("x")])]);
        assert!(math(vec![func]).contains("<mo>\u{2061}</mo>"));
        let hat = n("acc", vec![e(vec![r("x")])]);
        assert!(math(vec![hat]).contains("<mo>\u{02C6}</mo>"));
        let low = n("limLow", vec![e(vec![r("lim")]), n("lim", vec![r("n")])]);
        assert!(math(vec![low]).starts_with("<math><mrow><munder>"));
    }

    /// What Excel 16.0.20729 draws for equations of our own (29 December 2026).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_11__lines_scripts_and_functions_are_spaced_as_in_excel() {
        // `&` says where the lines of an array are aligned and is not shown.
        let lines = math(vec![n("eqArr", vec![e(vec![r("y&=2"), r("x")]), e(vec![r("&=7")])])]);
        assert_eq!(lines, "<math><mrow><mtable class=\"dna-math-aligned\">\
            <mtr><mtd><mrow><mi>y</mi></mrow></mtd><mtd><mrow><mo>=</mo><mn>2</mn><mi>x</mi></mrow></mtd></mtr>\
            <mtr><mtd><mrow></mrow></mtd><mtd><mrow><mo>=</mo><mn>7</mn></mrow></mtd></mtr></mtable></mrow></math>");
        assert!(math(vec![n("eqArr", vec![e(vec![r("x")])])]).contains("<mtable><mtr>"));
        // No room beside an operator in small letters.
        let below = n("sSub", vec![e(vec![r("y=")]), n("sub", vec![r("i,j")])]);
        assert_eq!(math(vec![below]), "<math><mrow><msub><mrow><mi>y</mi><mo>=</mo></mrow><mrow><mi>i</mi><mo lspace=\"0\" rspace=\"0\">,</mo><mi>j</mi></mrow></msub></mrow></math>");
        // `f x` has a space, `f(x)` none; brackets around letters alone do not grow.
        let of = |argument| math(vec![n("func", vec![n("fName", vec![r("f")]), e(vec![argument])])]);
        assert!(of(r("x")).contains("<mspace"));
        let brackets = of(n("d", vec![e(vec![r("x")])]));
        assert!(!brackets.contains("<mspace") && brackets.contains("<mo fence=\"true\" stretchy=\"false\">(</mo>"), "{brackets}");
        assert!(!math(vec![n("d", vec![e(vec![n("sSup", vec![e(vec![r("x")]), n("sup", vec![r("2")])])])])]).contains("stretchy"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_11__anything_outside_the_subset_leaves_the_line_of_text() {
        assert!(convert(&n("oMath", vec![n("borderBox", vec![e(vec![r("x")])])]), false).is_none());
        assert!(convert(&n("oMath", vec![n("f", vec![n("num", vec![n("phant", vec![])]), n("den", vec![r("b")])])]), false).is_none());
        // One on a line of its own says how it is aligned.
        let para = n("oMathPara", vec![
            n("oMathParaPr", vec![with("jc", &[("m:val", "left")], vec![])]),
            n("oMath", vec![r("x")]),
            n("oMath", vec![r("y")]),
        ]);
        let line = |letter: &str| format!("<math class=\"dna-math-line\"><mrow><mi>{letter}</mi></mrow></math>");
        assert_eq!(convert(&para, true).unwrap(), format!("{}<br>{}", line("x"), line("y")));
        // So does a bare one that is alone in its paragraph: in the middle.
        assert_eq!((alignment(&para), alignment(&n("oMath", vec![r("x")]))), ("l", "ctr"));
        assert_eq!(convert(&n("oMath", vec![r("x")]), true).unwrap(), line("x"));
    }
}
