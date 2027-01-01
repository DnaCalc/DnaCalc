//! Read a clipboard table without inserting pasted content into the page.
use calc_skin::clipboard::{COPY_CELL_LIMIT, CellStyle, TableStyles, escape, matrix_shape};
use calc_skin::{BorderLine, EdgeStroke, FormatColor};
use leptos::prelude::{document, window};
use wasm_bindgen::JsCast;

pub const TEXT_LIMIT: usize = 8_000_000;

/// Per-page or worker identity prevents another tab's clipboard token from selecting a local snapshot.
pub fn session_nonce() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        let mut bytes = [0u8; 16];
        let crypto = js_sys::Reflect::get(&js_sys::global(), &"crypto".into())
            .ok()
            .and_then(|v| v.dyn_into::<web_sys::Crypto>().ok());
        if crypto.is_some_and(|crypto| crypto.get_random_values_with_u8_array(&mut bytes).is_ok()) {
            return bytes.iter().map(|b| format!("{b:02x}")).collect();
        }
        String::new() // Missing crypto disables implicit internal matching; explicit snapshot paste still works.
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        format!(
            "native-{}",
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        )
    }
}

fn has_method(clipboard: &web_sys::Clipboard, method: &str) -> bool {
    js_sys::Reflect::get(clipboard, &method.into()).is_ok_and(|value| value.is_function())
}

pub async fn write_system(text: &str, html: &str) -> Result<(), wasm_bindgen::JsValue> {
    let clipboard = window().navigator().clipboard();
    if !has_method(&clipboard, "write") {
        return Err("Clipboard tables are unavailable".into());
    }
    let items = js_sys::Object::new();
    for (kind, text) in [("text/plain", text), ("text/html", html)] {
        let parts = js_sys::Array::new();
        parts.push(&text.into());
        let options = web_sys::BlobPropertyBag::new();
        options.set_type(kind);
        let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options)?;
        js_sys::Reflect::set(&items, &kind.into(), &blob)?;
    }
    let item = web_sys::ClipboardItem::new_with_record_from_str_to_blob_promise(&items)?;
    let list = js_sys::Array::new();
    list.push(&item);
    wasm_bindgen_futures::JsFuture::from(clipboard.write(&list)).await?;
    Ok(())
}

pub async fn read_system() -> Result<(String, String), wasm_bindgen::JsValue> {
    let clipboard = window().navigator().clipboard();
    if !has_method(&clipboard, "read") {
        if !has_method(&clipboard, "readText") {
            return Err("The system clipboard is unavailable".into());
        }
        let text = wasm_bindgen_futures::JsFuture::from(clipboard.read_text()).await?;
        return Ok((text.as_string().unwrap_or_default(), String::new()));
    }
    let result = wasm_bindgen_futures::JsFuture::from(clipboard.read()).await?;
    let items = js_sys::Array::from(&result);
    let mut text = String::new();
    let mut html = String::new();
    for value in items.iter() {
        let item = value.dyn_into::<web_sys::ClipboardItem>()?;
        for kind in ["text/html", "text/plain"] {
            if !item.types().includes(&kind.into(), 0) {
                continue;
            }
            let blob = wasm_bindgen_futures::JsFuture::from(item.get_type(kind))
                .await?
                .dyn_into::<web_sys::Blob>()?;
            let value = wasm_bindgen_futures::JsFuture::from(blob.text())
                .await?
                .as_string()
                .unwrap_or_default();
            if kind == "text/html" {
                html = value;
            } else {
                text = value;
            }
        }
        if !text.is_empty() || !html.is_empty() {
            break;
        }
    }
    Ok((text, html))
}

/// A CSS colour: `#rgb`, `#rrggbb`, `rgb(…)`, or one of the names Office writes for its
/// standard colours (the sixteen of HTML 4).
fn rgb(value: &str) -> Option<[u8; 3]> {
    const NAMES: [(&str, u32); 19] = [
        ("black", 0), ("silver", 0xc0c0c0), ("gray", 0x808080), ("grey", 0x808080), ("white", 0xffffff),
        ("maroon", 0x800000), ("red", 0xff0000), ("purple", 0x800080), ("fuchsia", 0xff00ff),
        ("magenta", 0xff00ff), ("green", 0x008000), ("lime", 0x00ff00), ("olive", 0x808000),
        ("yellow", 0xffff00), ("navy", 0x000080), ("blue", 0x0000ff), ("teal", 0x008080),
        ("aqua", 0x00ffff), ("cyan", 0x00ffff),
    ];
    if let Some((_, n)) = NAMES.iter().find(|(name, _)| *name == value) {
        return Some([(n >> 16) as u8, (n >> 8) as u8, *n as u8]);
    }
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(hex, 16).ok()?;
        return match hex.len() {
            3 => Some([((n >> 8) * 17) as u8, (((n >> 4) & 15) * 17) as u8, ((n & 15) * 17) as u8]),
            6 => Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]),
            _ => None,
        };
    }
    let channels = value.strip_prefix("rgb(")?.strip_suffix(')')?;
    let mut parts = channels.split(',').map(|s| s.trim().parse::<u8>().ok());
    let rgb = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(rgb)
}

/// One border: `.5pt solid windowtext`, `2px dashed #ccc`, `none`. Widths and line names are the
/// ones Office writes (Microsoft Office HTML and XML Reference); a page's own in pixels count
/// one, two and three or more as thin, medium and thick.
fn stroke(value: &str) -> Option<EdgeStroke> {
    let mut width = 1; // CSS's own default, medium.
    let mut line = None;
    let mut color = FormatColor::Automatic;
    for word in value.replace(", ", ",").split_ascii_whitespace() {
        let sized = |unit: &str| word.strip_suffix(unit).and_then(|n| n.parse::<f64>().ok());
        if let Some(points) = sized("pt") {
            width = if points <= 0.0 { return Some(EdgeStroke::NONE) } else if points < 1.0 { 0 } else if points < 1.5 { 1 } else { 2 };
        } else if let Some(pixels) = sized("px") {
            width = if pixels <= 0.0 { return Some(EdgeStroke::NONE) } else if pixels < 2.0 { 0 } else if pixels < 3.0 { 1 } else { 2 };
        } else {
            match word {
                "0" | "none" | "hidden" => return Some(EdgeStroke::NONE),
                "thin" => width = 0,
                "medium" => width = 1,
                "thick" => width = 2,
                "solid" | "double" | "hairline" | "dotted" | "dashed" | "dot-dash" | "dot-dot-dash"
                | "dot-dash-slanted" => line = Some(word.to_owned()),
                "windowtext" => {}
                other => color = FormatColor::Rgb(rgb(other)?),
            }
        }
    }
    let pick = |thin, medium| if width == 0 { thin } else { medium };
    Some(EdgeStroke {
        line: match line?.as_str() {
            "solid" if width == 2 => BorderLine::Thick,
            "solid" => pick(BorderLine::Thin, BorderLine::Medium),
            "double" => BorderLine::Double,
            "hairline" => BorderLine::Hair,
            "dotted" => BorderLine::Dotted,
            "dashed" => pick(BorderLine::Dashed, BorderLine::MediumDashed),
            "dot-dash" => pick(BorderLine::DashDot, BorderLine::MediumDashDot),
            "dot-dot-dash" => pick(BorderLine::DashDotDot, BorderLine::MediumDashDotDot),
            _ => BorderLine::SlantDashDot,
        },
        color,
    })
}

/// The code of an `mso-number-format`. Office escapes punctuation with a backslash and writes a
/// character as four hex digits (`\#\,\#\#0\.00`, `\0022kg\0022`), and names some built-in formats.
fn number_format(value: &str) -> Option<String> {
    let mut code = String::new();
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            code.push(ch);
            continue;
        }
        let mut hex = String::new();
        while hex.len() < 4 && let Some(digit) = chars.next_if(char::is_ascii_hexdigit) {
            hex.push(digit);
        }
        if hex.is_empty() {
            code.push(chars.next()?);
        } else {
            code.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
        }
    }
    let named = match code.to_ascii_lowercase().as_str() {
        "general" | "general number" => "General",
        "fixed" => "0.00",
        "standard" => "#,##0.00",
        "percent" => "0.00%",
        "scientific" => "0.00E+00",
        "short date" => "m/d/yyyy",
        "medium date" => "d-mmm-yy",
        "short time" => "h:mm",
        "medium time" => "h:mm AM/PM",
        "long time" => "h:mm:ss AM/PM",
        "general date" | "long date" | "currency" | "yes/no" | "true/false" | "on/off" | "" => return None,
        _ => return Some(code),
    };
    Some(named.into())
}

/// Accept literal cell properties only. No CSS, URLs or class names reach the document.
fn cell_style(css: &Css, declarations: &str) -> CellStyle {
    use calc_skin::{HorizontalAlignment, VerticalAlignment};
    let mut style = CellStyle::default();
    for declaration in declarations.split(';') {
        let Some((key, value)) = declaration.split_once(':') else { continue };
        let written = value.trim();
        let value = written.to_ascii_lowercase();
        match (key.trim().to_ascii_lowercase().as_str(), value.as_str()) {
            ("font-weight", "bold" | "700" | "800" | "900") => style.bold = Some(true),
            ("font-weight", "normal" | "400") => style.bold = Some(false),
            ("font-style", "italic" | "oblique") => style.italic = Some(true),
            ("font-style", "normal") => style.italic = Some(false),
            ("text-decoration" | "text-decoration-line", value) => {
                if value == "none" {
                    style.underline = Some(false);
                    style.strike = Some(false);
                } else if !value.is_empty() && value.split_ascii_whitespace().all(|word| matches!(word, "underline" | "line-through")) {
                    style.underline = Some(value.contains("underline"));
                    style.strike = Some(value.contains("line-through"));
                }
            }
            ("color", value) => style.color = rgb(value).or(style.color),
            ("background-color" | "background", value) => style.background = rgb(value).or(style.background),
            ("text-align", "center") => style.horizontal = Some(HorizontalAlignment::Center),
            ("text-align", "left") => style.horizontal = Some(HorizontalAlignment::Left),
            ("text-align", "right") => style.horizontal = Some(HorizontalAlignment::Right),
            ("vertical-align", "top") => style.vertical = Some(VerticalAlignment::Top),
            ("vertical-align", "middle") => style.vertical = Some(VerticalAlignment::Center),
            ("vertical-align", "bottom") => style.vertical = Some(VerticalAlignment::Bottom),
            ("white-space", "normal") => style.wrap = Some(true),
            ("white-space", "nowrap") => style.wrap = Some(false),
            ("font-size", value) => {
                if let Some(points) = value.strip_suffix("pt").and_then(|n| n.parse::<f64>().ok())
                    && (1.0..=409.0).contains(&points)
                {
                    style.font_size = Some(points.to_string());
                }
            }
            ("font-family", _) => {
                let first = css.text(written.split(',').next().unwrap_or_default().trim());
                let generic = ["serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui", "inherit", "initial"];
                if !first.is_empty() && first.chars().count() <= 31
                    && first.chars().all(|c| c.is_alphanumeric() || " -_.".contains(c))
                    && !generic.contains(&first.to_ascii_lowercase().as_str())
                {
                    style.font_name = Some(first.to_owned());
                }
            }
            ("mso-number-format", _) => style.number_format = number_format(css.text(written)).or(style.number_format),
            ("border", value) => if let Some(line) = stroke(value) { style.borders = [Some(line); 4] },
            ("border-top", value) => style.borders[0] = stroke(value).or(style.borders[0]),
            ("border-right", value) => style.borders[1] = stroke(value).or(style.borders[1]),
            ("border-bottom", value) => style.borders[2] = stroke(value).or(style.borders[2]),
            ("border-left", value) => style.borders[3] = stroke(value).or(style.borders[3]),
            _ => {}
        }
    }
    style
}

/// A class can occur in several rules and a cell can have several classes. The rules keep their
/// source order, and each class attribute is resolved once, so a cell never scans the sheet.
#[derive(Default)]
struct ClassRules {
    classes: std::collections::BTreeMap<String, Vec<(usize, CellStyle)>>,
    resolved: std::collections::BTreeMap<String, CellStyle>,
    order: usize,
}

impl ClassRules {
    fn read(&mut self, sheet: &str) {
        self.resolved.clear();
        let css = Css::read(sheet);
        let mut rest = css.literals.trim().trim_start_matches("<!--");
        while let Some((selector, body)) = rest.split_once('{') {
            // Skip a whole nested block (for example @media), including all
            // its rules, without dropping the unconditional rules after it.
            let mut depth = 1;
            let Some((end, _)) = body.match_indices(['{', '}']).find(|&(_, brace)| {
                if brace == "{" {
                    depth += 1
                } else {
                    depth -= 1
                }
                depth == 0
            }) else {
                break;
            };
            let declarations = &body[..end];
            rest = &body[end + 1..];
            if declarations.contains('{') {
                continue;
            }
            let Some(class) = selector.trim().strip_prefix('.') else {
                continue;
            };
            if class.is_empty()
                || !class
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                continue;
            }
            let style = cell_style(&css, declarations);
            if style == CellStyle::default() {
                continue;
            }
            self.order += 1;
            self.classes.entry(class.to_owned()).or_default().push((self.order, style));
        }
    }

    fn resolve(&mut self, names: &str, inline: CellStyle) -> CellStyle {
        if !self.resolved.contains_key(names) {
            let mut rules: Vec<_> = names.split_ascii_whitespace().filter_map(|s| self.classes.get(s)).flatten().collect();
            rules.sort_by_key(|(order, _)| *order);
            let style = rules.into_iter().fold(CellStyle::default(), |style, (_, rule)| style.under(rule.clone()));
            self.resolved.insert(names.to_owned(), style);
        }
        self.resolved[names].clone().under(inline)
    }
}

/// Style text whose strings are set aside, so that punctuation inside comments or strings
/// (including quoted spreadsheet formats) is no rule or declaration boundary.
struct Css {
    literals: String,
    strings: Vec<String>,
}

impl Css {
    const STRING: char = '\u{e000}';

    /// A value's text: the string it names, or the value as written.
    fn text<'a>(&'a self, value: &'a str) -> &'a str {
        let index = value.strip_prefix(Self::STRING).and_then(|n| n.parse::<usize>().ok());
        index.and_then(|index| self.strings.get(index)).map_or(value, String::as_str)
    }

    fn read(css: &str) -> Self {
        let mut out = String::new();
        let mut strings = Vec::new();
        let mut chars = css.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '/' if chars.next_if_eq(&'*').is_some() => {
                    while let Some(c) = chars.next() {
                        if c == '*' && chars.next_if_eq(&'/').is_some() {
                            break;
                        }
                    }
                    out.push(' ');
                }
                '\'' | '"' => {
                    let mut text = String::new();
                    while let Some(ch) = chars.next() {
                        if ch == c {
                            break;
                        }
                        text.push(ch);
                        if ch == '\\' {
                            text.extend(chars.next());
                        }
                    }
                    out.push_str(&format!("{}{}", Self::STRING, strings.len()));
                    strings.push(text);
                }
                _ => out.push(c),
            }
        }
        Self { literals: out, strings }
    }
}

/// A `style` attribute, whose quotes can be written as entities.
fn inline_style(attribute: &str) -> CellStyle {
    let plain = attribute.replace("&quot;", "\"").replace("&#34;", "\"").replace("&#39;", "'").replace("&amp;", "&");
    let css = Css::read(&plain);
    cell_style(&css, &css.literals)
}

fn unconditional_css(attrs: &str) -> bool {
    attributes(attrs).all(|(name, value)| match name.as_str() {
        "type" => value.trim().eq_ignore_ascii_case("text/css"),
        "media" => value.trim().eq_ignore_ascii_case("all"),
        _ => true,
    })
}

fn attributes(mut attrs: &str) -> impl Iterator<Item = (String, &str)> {
    std::iter::from_fn(move || {
        while !attrs.trim_start().is_empty() {
            attrs = attrs.trim_start();
            let len = attrs
                .find(|c: char| c.is_ascii_whitespace() || c == '=' || c == '/')
                .unwrap_or(attrs.len());
            if len == 0 {
                attrs = &attrs[1..];
                continue;
            }
            let key = attrs[..len].to_ascii_lowercase();
            attrs = attrs[len..].trim_start();
            if !attrs.starts_with('=') {
                continue;
            }
            attrs = attrs[1..].trim_start();
            let value = if attrs.starts_with(['\'', '"']) {
                let quote = attrs.as_bytes()[0] as char;
                attrs = &attrs[1..];
                let len = attrs.find(quote).unwrap_or(attrs.len());
                let value = &attrs[..len];
                attrs = &attrs[(len + 1).min(attrs.len())..];
                value
            } else {
                let len = attrs.find(|c: char| c.is_ascii_whitespace()).unwrap_or(attrs.len());
                let value = &attrs[..len];
                attrs = &attrs[len..];
                value
            };
            return Some((key, value));
        }
        None
    })
}

/// Reconstruct only table structure before asking the browser to parse it. Inert templates still
/// report CSP violations for style attributes in some browsers, so those never reach the parser.
pub fn table_markup(html: &str) -> String {
    markup(html, None)
}

fn markup(html: &str, mut styles: Option<&mut Vec<CellStyle>>) -> String {
    let mut out = String::new();
    let mut rest = html;
    let mut blocked = None::<String>;
    let mut rules = ClassRules::default();
    let mut sheet: Option<&str> = None;
    while !rest.is_empty() {
        let Some(start) = rest.find('<') else {
            if blocked.is_none() {
                out.push_str(rest);
            }
            break;
        };
        if blocked.is_none() {
            out.push_str(&rest[..start]);
        }
        rest = &rest[start..];
        if rest.starts_with("<!--") {
            if let Some(end) = rest.find("-->") {
                rest = &rest[end + 3..];
                continue;
            } else {
                break;
            }
        }
        let mut quote = None;
        let mut end = None;
        for (index, ch) in rest.char_indices().skip(1) {
            if let Some(held) = quote {
                if ch == held {
                    quote = None;
                }
            } else if matches!(ch, '\'' | '"') {
                quote = Some(ch);
            } else if ch == '>' {
                end = Some(index);
                break;
            }
        }
        let Some(end) = end else {
            if blocked.is_none() {
                out.push_str("&lt;");
                out.push_str(&rest[1..]);
            }
            break;
        };
        let tag = rest;
        let inside = rest[1..end].trim();
        rest = &rest[end + 1..];
        let closing = inside.starts_with('/');
        let inside = inside.trim_start_matches('/').trim_start();
        let n = inside
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .unwrap_or(inside.len());
        let name = inside[..n].to_ascii_lowercase();
        let attrs = &inside[n..];
        if let Some(held) = &blocked {
            if closing && &name == held {
                if let Some(css) = sheet.take() {
                    // Both slices end at the end of the clipboard. Include any
                    // HTML comment wrapper skipped by the markup scanner.
                    rules.read(&css[..css.len() - tag.len()]);
                }
                blocked = None;
            }
            continue;
        }
        if matches!(name.as_str(), "script" | "style" | "template") {
            if !closing {
                if styles.is_some() && name == "style" && unconditional_css(attrs) {
                    sheet = Some(rest);
                }
                blocked = Some(name);
            }
            continue;
        }
        if !matches!(
            name.as_str(),
            "table" | "thead" | "tbody" | "tfoot" | "tr" | "td" | "th" | "br"
        ) {
            continue;
        }
        out.push('<');
        if closing {
            out.push('/');
        }
        out.push_str(&name);
        let cell = styles.is_some() && matches!(name.as_str(), "td" | "th");
        let mut classes = "";
        let mut inline = CellStyle::default();
        for (key, value) in attributes(if closing { "" } else { attrs }) {
            if key == "style" && styles.is_some() {
                let written: String = value.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
                // Office lets a long text run over empty cells with a colspan that is no merged
                // cell, and ends a table with a row that only carries the column widths.
                if cell && written.contains("mso-ignore:colspan") {
                    out.push_str(" data-overflow=\"1\"");
                } else if name == "tr" && written.contains("display:none") {
                    out.push_str(" data-hidden=\"1\"");
                }
            }
            if cell {
                match key.as_str() {
                    "class" => classes = value,
                    "style" => inline = inline_style(value),
                    _ => {}
                }
            }
            // The number behind the shown text, where Office gives it.
            if cell && key == "x:num" && value.trim().parse::<f64>().is_ok_and(f64::is_finite) {
                out.push_str(&format!(" data-number=\"{}\"", escape(value.trim())));
            }
            if matches!(
                key.as_str(),
                "rowspan" | "colspan" | "data-dnacalc-clipboard" | "data-dnacalc-session"
            ) {
                out.push(' ');
                out.push_str(&key);
                out.push_str("=\"");
                out.push_str(&escape(value));
                out.push('"');
            }
        }
        // A browser can repair the table or reorder rows. Carry an index through
        // that repair instead of assuming source order matches the decoded cells.
        if cell && !closing && let Some(styles) = styles.as_deref_mut() {
            let style = rules.resolve(classes, std::mem::take(&mut inline));
            if style != CellStyle::default() {
                out.push_str(&format!(" data-cell-style=\"{}\"", styles.len()));
                styles.push(style);
            }
        }
        out.push('>');
    }
    out
}

/// A table can contain a DNA Calc copy token. Only the matching session can use it.
pub struct HtmlTable {
    pub rows: Vec<Vec<String>>,
    pub styles: TableStyles,
    pub token: Option<(String, u64)>,
}

/// No table means the caller can use plain text. A rejected table must not
/// silently fall back to text that has lost cell boundaries.
pub fn decode_html(html: &str) -> Result<Option<HtmlTable>, String> {
    if html.is_empty() {
        return Ok(None);
    }
    if html.len() > TEXT_LIMIT {
        return Err("The clipboard HTML is too large".to_owned());
    }
    let doc = document();
    let template = doc
        .create_element("template")
        .map_err(|_| "HTML parsing is unavailable")?
        .dyn_into::<web_sys::HtmlTemplateElement>()
        .map_err(|_| "HTML parsing is unavailable")?;
    let mut cell_styles = Vec::new();
    template.set_inner_html(&markup(html, Some(&mut cell_styles)));
    let Some(table) = template
        .content()
        .query_selector("table")
        .map_err(|_| "Cannot read the clipboard table")?
    else {
        return Ok(None);
    };
    if table.query_selector("table").ok().flatten().is_some() {
        return Err("Nested clipboard tables are not modelled".to_owned());
    }
    let token = table
        .get_attribute("data-dnacalc-clipboard")
        .and_then(|id| id.parse().ok())
        .zip(table.get_attribute("data-dnacalc-session"))
        .map(|(token, session)| (session, token));
    let elements = table
        .query_selector_all("tr")
        .map_err(|_| "Cannot read the clipboard rows")?;
    let count = elements.length() as usize;
    // Every cell by its place: a cell that spans rows or columns fills the ones it covers.
    let mut grid: Vec<Vec<Option<(String, CellStyle)>>> = vec![Vec::new(); count];
    let mut hidden = vec![false; count];
    let mut total = 0;
    for i in 0..count {
        let tr = elements
            .item(i as u32)
            .unwrap()
            .dyn_into::<web_sys::Element>()
            .unwrap();
        hidden[i] = tr.has_attribute("data-hidden");
        let cells = tr
            .query_selector_all(":scope > td, :scope > th")
            .map_err(|_| "Cannot read clipboard cells")?;
        let mut column = 0;
        for j in 0..cells.length() {
            let cell = cells
                .item(j)
                .unwrap()
                .dyn_into::<web_sys::Element>()
                .unwrap();
            let span = |name: &str| match cell.get_attribute(name) {
                Some(text) => text.trim().parse::<usize>().ok().filter(|n| (1..=COPY_CELL_LIMIT).contains(n))
                    .ok_or("A cell of the clipboard table has an unusable span"),
                None => Ok(1),
            };
            let (down, across) = (span("rowspan")?.min(count - i), span("colspan")?);
            total += down.saturating_mul(across);
            if total > COPY_CELL_LIMIT {
                return Err("The clipboard table is too large".to_owned());
            }
            // Replace only inert break elements, then read text. Hidden/script content is removed.
            for tag in ["script,style,template", "br"] {
                let nodes = cell
                    .query_selector_all(tag)
                    .map_err(|_| "Cannot read clipboard text")?;
                for k in 0..nodes.length() {
                    let node = nodes.item(k).unwrap();
                    if tag == "br" {
                        node.set_text_content(Some("\n"));
                        let text = doc.create_text_node("\n");
                        let _ = node.parent_node().unwrap().replace_child(&text, &node);
                    } else {
                        let _ = node.parent_node().unwrap().remove_child(&node);
                    }
                }
            }
            let style = cell.get_attribute("data-cell-style")
                .and_then(|id| id.parse::<usize>().ok())
                .and_then(|id| cell_styles.get(id))
                .cloned()
                .unwrap_or_default();
            // Office writes an empty cell that has a border as one no-break space.
            let number = cell.get_attribute("data-number");
            let text = number.or_else(|| cell.text_content()).filter(|text| text != "\u{a0}").unwrap_or_default();
            while grid[i].get(column).is_some_and(Option::is_some) {
                column += 1;
            }
            place(&mut grid, (i, column), (down, across), text, style, cell.has_attribute("data-overflow"))?;
            column += across;
        }
    }
    // A row with fewer cells than the others ends in empty ones. Safari leaves out the last cell of a table when it is empty.
    let width = grid.iter().map(Vec::len).max().unwrap_or(0);
    grid.iter_mut().filter(|row| !row.is_empty()).for_each(|row| row.resize(width, None));
    let mut rows = Vec::new();
    let mut styles = TableStyles::new();
    let mut offset = 0;
    for (row, hidden) in grid.into_iter().zip(hidden) {
        let blank = |cell: &Option<(String, CellStyle)>| {
            cell.as_ref().is_none_or(|(text, style)| text.trim().is_empty() && style.merge.is_none())
        };
        if row.is_empty() || (hidden && row.iter().all(blank)) {
            continue;
        }
        rows.push(row.into_iter().map(|cell| {
            let (text, style) = cell.unwrap_or_default();
            if style != CellStyle::default() {
                styles.insert(offset, style);
            }
            offset += 1;
            text
        }).collect::<Vec<_>>());
    }
    matrix_shape(&rows)?;
    Ok(Some(HtmlTable { rows, styles, token }))
}

/// Puts a cell and the cells it covers in the grid. The parts of a merged cell share its format,
/// each with the edges it has on the outside, as Excel keeps them.
fn place(
    grid: &mut [Vec<Option<(String, CellStyle)>>],
    (top, left): (usize, usize),
    (down, across): (usize, usize),
    text: String,
    style: CellStyle,
    overflow: bool,
) -> Result<(), String> {
    let merge = !overflow && down * across > 1;
    let mut text = Some(text);
    for row in 0..down {
        let line = &mut grid[top + row];
        if line.len() < left + across {
            line.resize(left + across, None);
        }
        for column in 0..across {
            let mut style = style.clone();
            if merge {
                let outside = [row == 0, column + 1 == across, row + 1 == down, column == 0];
                for (edge, outside) in style.borders.iter_mut().zip(outside) {
                    *edge = edge.filter(|_| outside);
                }
                if row == 0 && column == 0 {
                    style.merge = Some((down as u32, across as u32));
                }
            }
            let slot = &mut line[left + column];
            if slot.replace((text.take().unwrap_or_default(), style)).is_some() {
                return Err("Cells of the clipboard table overlap".to_owned());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn clipboard_classes_follow_rule_order_without_exposing_styles_to_the_page() {
        let html = concat!(
            "<style type='text/css'><!--\n",
            ".xl65 {font-weight:700; color:#126; background:#fc6}\n",
            ".xl66 {font-style:italic; color:#951}\n",
            ".xl65 {font-weight:normal}\n",
            "--></style><table><tr>",
            "<td class='xl66 xl65'>A</td>",
            "<th style='color:#264;font-weight:bold' class=xl65>B</th>",
            "<td class=xl65></td><td class=XL65>C</td></tr></table>"
        );
        let mut styles = Vec::new();
        assert_eq!(
            markup(html, Some(&mut styles)),
            concat!(
                "<table><tr><td data-cell-style=\"0\">A</td><th data-cell-style=\"1\">B</th>",
                "<td data-cell-style=\"2\"></td><td>C</td></tr></table>"
            )
        );
        let first = CellStyle {
            bold: Some(false),
            color: Some([17, 34, 102]),
            background: Some([255, 204, 102]),
            ..Default::default()
        };
        assert_eq!(styles, [
            CellStyle { italic: Some(true), color: Some([153, 85, 17]), ..first.clone() },
            CellStyle { bold: Some(true), color: Some([34, 102, 68]), ..first.clone() },
            first,
        ]);
        assert_eq!(table_markup(html), "<table><tr><td>A</td><th>B</th><td></td><td>C</td></tr></table>");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn clipboard_classes_ignore_inactive_rules_and_quoted_declarations() {
        let html = concat!(
            "<template><style>.x {color:#000}</style></template>",
            "<style media='print'>.x {background:#123}</style>",
            "<STYLE>/* .x {color:#abc} */ .x:hover {font-weight:bold}",
            ".x {mso-number-format:'0; color:#fed; }'; text-align:right}",
            "@media print { .x {font-style:italic} .x {color:#000} }",
            ".x {text-decoration:underline}</STYLE>",
            "<table><tr><td class=x>42</td><td>0</td></tr></table>"
        );
        let mut styles = Vec::new();
        assert_eq!(
            markup(html, Some(&mut styles)),
            "<table><tr><td data-cell-style=\"0\">42</td><td>0</td></tr></table>"
        );
        assert_eq!(styles, [CellStyle {
            horizontal: Some(calc_skin::HorizontalAlignment::Right),
            number_format: Some("0; color:#fed; }".into()),
            underline: Some(true),
            strike: Some(false),
            ..Default::default()
        }]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_typed_cell_properties_survive_clipboard_markup() {
        let html = concat!(
            "<style>td{color:red}</style><table style='color:#444'><tr>",
            "<th data-cell-style='42' onclick='bad' style='FONT-WEIGHT:700; color:#126; text-align:center'>A</th>",
            "<td style='background-image:url(bad); color:var(--other); font-style:italic'>B</td>",
            "<td style='color:#123456; background:rgb(255, 204, 102); text-decoration:underline line-through'></td>",
            "<td style='color:#xyz; background-color:rgb(1,2,300); color:rgb(1,2,3,4)'>C</td></tr></table>"
        );
        let mut styles = Vec::new();
        assert_eq!(
            markup(html, Some(&mut styles)),
            concat!(
                "<table><tr><th data-cell-style=\"0\">A</th><td data-cell-style=\"1\">B</td>",
                "<td data-cell-style=\"2\"></td><td>C</td></tr></table>"
            )
        );
        assert_eq!(styles, [
            CellStyle {
                bold: Some(true),
                color: Some([17, 34, 102]),
                horizontal: Some(calc_skin::HorizontalAlignment::Center),
                ..Default::default()
            },
            CellStyle { italic: Some(true), ..Default::default() },
            CellStyle {
                color: Some([18, 52, 86]),
                background: Some([255, 204, 102]),
                underline: Some(true),
                strike: Some(true),
                ..Default::default()
            }
        ]);
        assert_eq!(table_markup(html), "<table><tr><th>A</th><td>B</td><td></td><td>C</td></tr></table>");
    }

    /// The shapes Office writes: Microsoft Office HTML and XML Reference.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn office_number_formats_borders_and_fonts_are_read() {
        let html = concat!(
            "<style><!--table\n\t{mso-displayed-decimal-separator:\"\\.\";}\n",
            "td\n\t{color:black; font-size:11.0pt; mso-number-format:General; border:none;}\n",
            ".xl65\n\t{mso-number-format:\"\\#\\,\\#\\#0\\.00\\0022 kg\\0022\";\n\tborder:.5pt solid windowtext;\n\tborder-left:none;}\n",
            ".xl66\n\t{mso-number-format:\"\\@\";font-size:14.0pt;font-family:\"Aptos Display\", sans-serif;\n",
            "\tborder-bottom:2.0pt double red;vertical-align:middle;white-space:normal;}\n--></style>",
            "<table><tr><td class=xl65>1,234.50 kg</td>",
            "<td class=xl66 style='border-top:1.0pt dot-dash #4472C4;mso-number-format:&quot;m\\/d\\/yyyy&quot;'>x</td>",
            "<td style='mso-number-format:Percent;border:2px solid rgb(1, 2, 3)'>5%</td>",
            "<td colspan=2 style='mso-ignore:colspan'>long</td></tr>",
            "<tr height=0 style='display:none'><td width=64></td></tr></table>"
        );
        let mut styles = Vec::new();
        let markup = markup(html, Some(&mut styles));
        assert!(markup.contains("<td colspan=\"2\" data-overflow=\"1\">") || markup.contains("<td data-overflow=\"1\" colspan=\"2\">"), "{markup}");
        assert!(markup.contains("<tr data-hidden=\"1\">"), "{markup}");
        let edge = |line, color| Some(EdgeStroke { line, color });
        let thin = edge(BorderLine::Thin, FormatColor::Automatic);
        assert_eq!(styles, [
            CellStyle {
                number_format: Some("#,##0.00\" kg\"".into()),
                borders: [thin, thin, thin, Some(EdgeStroke::NONE)],
                ..Default::default()
            },
            CellStyle {
                number_format: Some("m/d/yyyy".into()),
                font_size: Some("14".into()),
                font_name: Some("Aptos Display".into()),
                vertical: Some(calc_skin::VerticalAlignment::Center),
                wrap: Some(true),
                borders: [
                    edge(BorderLine::MediumDashDot, FormatColor::Rgb([0x44, 0x72, 0xc4])),
                    None,
                    edge(BorderLine::Double, FormatColor::Rgb([255, 0, 0])),
                    None,
                ],
                ..Default::default()
            },
            CellStyle {
                number_format: Some("0.00%".into()),
                borders: [edge(BorderLine::Medium, FormatColor::Rgb([1, 2, 3])); 4],
                ..Default::default()
            },
        ]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_merged_cell_fills_what_it_covers_and_keeps_its_outside_edges() {
        let mut grid = vec![Vec::new(); 2];
        let line = Some(EdgeStroke { line: BorderLine::Thin, color: FormatColor::Automatic });
        let style = CellStyle { bold: Some(true), borders: [line; 4], ..Default::default() };
        place(&mut grid, (0, 1), (2, 2), "Total".into(), style, false).unwrap();
        let at = |row: usize, column: usize| grid[row][column].clone().unwrap();
        assert_eq!(grid[0][0], None);
        assert_eq!((at(0, 1).0.as_str(), at(0, 1).1.merge), ("Total", Some((2, 2))));
        assert_eq!(at(0, 1).1.borders, [line, None, None, line]);
        assert_eq!((at(1, 2).0.as_str(), at(1, 2).1.merge, at(1, 2).1.bold), ("", None, Some(true)));
        assert_eq!(at(1, 2).1.borders, [None, line, line, None]);
        assert!(place(&mut grid, (1, 2), (1, 1), String::new(), CellStyle::default(), false).is_err());
    }
}
