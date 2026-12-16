//! Read a clipboard table without inserting pasted content into the page.
use calc_skin::clipboard::{CellStyle, TableStyles, escape, matrix_shape};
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

fn rgb(value: &str) -> Option<[u8; 3]> {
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

/// Accept literal cell properties only. No CSS, URLs or class names reach the document.
fn inline_style(value: &str) -> CellStyle {
    use calc_skin::HorizontalAlignment;
    let mut style = CellStyle::default();
    for declaration in value.split(';') {
        let Some((key, value)) = declaration.split_once(':') else { continue };
        let value = value.trim().to_ascii_lowercase();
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
            _ => {}
        }
    }
    style
}

/// A class can occur in several rules and a cell can have several classes. Keep
/// source order per property so looking up a cell never scans the whole sheet.
#[derive(Default)]
struct ClassStyle {
    bold: Option<(usize, bool)>,
    italic: Option<(usize, bool)>,
    underline: Option<(usize, bool)>,
    strike: Option<(usize, bool)>,
    color: Option<(usize, [u8; 3])>,
    background: Option<(usize, [u8; 3])>,
    horizontal: Option<(usize, calc_skin::HorizontalAlignment)>,
}

#[derive(Default)]
struct ClassRules {
    classes: std::collections::BTreeMap<String, ClassStyle>,
    order: usize,
}

impl ClassRules {
    fn read(&mut self, css: &str) {
        let literals = literal_css(css);
        let mut rest = literals.trim().trim_start_matches("<!--");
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
            let style = inline_style(declarations);
            if style == CellStyle::default() {
                continue;
            }
            self.order += 1;
            let rule = self.classes.entry(class.to_owned()).or_default();
            let order = self.order;
            rule.bold = style.bold.map(|v| (order, v)).or(rule.bold);
            rule.italic = style.italic.map(|v| (order, v)).or(rule.italic);
            rule.underline = style.underline.map(|v| (order, v)).or(rule.underline);
            rule.strike = style.strike.map(|v| (order, v)).or(rule.strike);
            rule.color = style.color.map(|v| (order, v)).or(rule.color);
            rule.background = style.background.map(|v| (order, v)).or(rule.background);
            rule.horizontal = style.horizontal.map(|v| (order, v)).or(rule.horizontal);
        }
    }

    fn resolve(&self, names: &str, inline: CellStyle) -> CellStyle {
        fn last<T>(values: impl Iterator<Item = (usize, T)>) -> Option<T> {
            values.max_by_key(|&(order, _)| order).map(|(_, v)| v)
        }
        let rules: Vec<_> = names
            .split_ascii_whitespace()
            .filter_map(|s| self.classes.get(s))
            .collect();
        if rules.is_empty() {
            return inline;
        }
        CellStyle {
            bold: inline.bold.or_else(|| last(rules.iter().filter_map(|r| r.bold))),
            italic: inline.italic.or_else(|| last(rules.iter().filter_map(|r| r.italic))),
            underline: inline
                .underline
                .or_else(|| last(rules.iter().filter_map(|r| r.underline))),
            strike: inline.strike.or_else(|| last(rules.iter().filter_map(|r| r.strike))),
            color: inline.color.or_else(|| last(rules.iter().filter_map(|r| r.color))),
            background: inline
                .background
                .or_else(|| last(rules.iter().filter_map(|r| r.background))),
            horizontal: inline
                .horizontal
                .or_else(|| last(rules.iter().filter_map(|r| r.horizontal))),
        }
    }
}

/// Do not interpret punctuation inside comments or strings (including quoted
/// spreadsheet formats) as rule or declaration boundaries.
fn literal_css(css: &str) -> String {
    let mut out = String::new();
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
                while let Some(ch) = chars.next() {
                    if ch == c {
                        break;
                    }
                    if ch == '\\' {
                        chars.next();
                    }
                }
                out.push('?');
            }
            _ => out.push(c),
        }
    }
    out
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
            if cell {
                match key.as_str() {
                    "class" => classes = value,
                    "style" => inline = inline_style(value),
                    _ => {}
                }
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
            let style = rules.resolve(classes, inline);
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
    let mut styles = TableStyles::new();
    let mut offset = 0;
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
    let mut rows = Vec::new();
    for i in 0..elements.length() {
        let tr = elements
            .item(i)
            .unwrap()
            .dyn_into::<web_sys::Element>()
            .unwrap();
        let cells = tr
            .query_selector_all(":scope > td, :scope > th")
            .map_err(|_| "Cannot read clipboard cells")?;
        let mut row = Vec::new();
        for j in 0..cells.length() {
            let cell = cells
                .item(j)
                .unwrap()
                .dyn_into::<web_sys::Element>()
                .unwrap();
            if ["rowspan", "colspan"]
                .iter()
                .any(|attr| cell.get_attribute(attr).is_some_and(|v| v != "1"))
            {
                return Err("Pasted merged HTML cells are not modelled; paste an unmerged table or plain text".to_owned());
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
            if let Some(style) = cell.get_attribute("data-cell-style")
                .and_then(|id| id.parse::<usize>().ok())
                .and_then(|id| cell_styles.get(id))
            {
                styles.insert(offset, *style);
            }
            offset += 1;
            row.push(cell.text_content().unwrap_or_default());
        }
        if !row.is_empty() {
            rows.push(row);
        }
    }
    matrix_shape(&rows)?;
    Ok(Some(HtmlTable { rows, styles, token }))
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
            CellStyle { italic: Some(true), color: Some([153, 85, 17]), ..first },
            CellStyle { bold: Some(true), color: Some([34, 102, 68]), ..first },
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
}
