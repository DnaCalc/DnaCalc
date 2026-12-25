//! Shared worksheet Forms markup. Captions and list items are plain workbook text.
use std::fmt::Write as _;

/// Only the visible state is needed to draw a control.
pub struct ControlFace<'a> {
    pub kind: &'a str,
    pub caption: Option<&'a str>,
    pub checked: &'a str,
    pub selected: Option<usize>,
    pub items: &'a [String],
    pub horizontal: bool,
    pub value: i64,
    pub min: i64,
    pub max: i64,
    /// A button's font and the place of its caption.
    pub look: Option<&'a crate::CaptionLook>,
    /// The items chosen in a list that allows several, from 1.
    pub chosen: Option<&'a [u32]>,
    pub disabled: bool,
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const FONT: &str = "font-family:'Segoe UI',Tahoma,sans-serif;color:#000;text-align:left;white-space:nowrap;overflow:hidden";
/// Excel 16's raised control face (dw1 Windows run, 2026-11-20): flat (240, 240, 240) with a black bottom and right
/// edge and a white top and left.
const FACE: &str = "background:#F0F0F0;border-style:solid;border-width:1px;border-color:#FFFFFF #000000 #000000 #FFFFFF";

/// The markup of `c` in a box `w` by `h` pixels at `zoom`. The parts a click acts on carry `data-act`: `toggle`, `item`
/// (with `data-index`), `dec`, `inc`, `select` (a combo box's list), `run`, and a scroll bar's `track` and `thumb`.
pub fn control_markup(c: ControlFace<'_>, w: f64, h: f64, zoom: f64) -> String {
    let font = 11.0 * zoom;
    let caption = escape(c.caption.unwrap_or(""));
    let mut out = String::new();
    match c.kind {
        "Button" => {
            let side = |side: Option<&str>, none| match side {
                Some("left" | "top") => "flex-start",
                Some("right" | "bottom") => "flex-end",
                Some(_) => "center",
                None => none,
            };
            let across = side(c.look.and_then(|look| look.across.as_deref()), "flex-start");
            let down = side(c.look.and_then(|look| look.down.as_deref()), "center");
            let own = c.look.and_then(|look| look.font.as_ref()).map(|font| format!(
                ";font:{} {} {}px '{}',Calibri,Carlito,sans-serif;color:{};text-decoration:{}{}",
                if font.italic { "italic" } else { "normal" }, if font.bold { "bold" } else { "normal" },
                font.size * 4.0 / 3.0 * zoom, escape(&font.face.replace(['\'', '\\', ';'], "")), escape(&font.color.replace(';', "")),
                if font.underline { "underline" } else { "none" }, if font.strikethrough { " line-through" } else { "" },
            )).unwrap_or_default().replace("none line-through", "line-through");
            // The caption wraps at the button's sides, as Excel's does.
            let align = match across { "flex-start" => "left", "flex-end" => "right", _ => "center" };
            let _ = write!(out, "<div data-act=\"run\" style=\"position:absolute;inset:0;box-sizing:border-box;{FACE};display:flex;align-items:{down};justify-content:{across};padding:0 {}px;font-size:{font}px;{FONT}{own};text-align:{align};white-space:pre-wrap;cursor:pointer\">{caption}</div>", 3.0 * zoom);
        }
        "CheckBox" | "Radio" => {
            let size = 13.0 * zoom;
            let radio = c.kind == "Radio";
            let mark = match (radio, c.checked) {
                (false, "Checked") => format!("<svg width=\"{size}\" height=\"{size}\" viewBox=\"0 0 13 13\"><path d=\"M3 6.5L5.5 9L10 3.5\" fill=\"none\" stroke=\"#000\" stroke-width=\"1.6\"/></svg>"),
                (false, "Mixed") => format!("<svg width=\"{size}\" height=\"{size}\" viewBox=\"0 0 13 13\"><rect x=\"3\" y=\"3\" width=\"7\" height=\"7\" fill=\"#000\"/></svg>"),
                (true, "Checked") => format!("<svg width=\"{size}\" height=\"{size}\" viewBox=\"0 0 13 13\"><circle cx=\"6.5\" cy=\"6.5\" r=\"3\" fill=\"#000\"/></svg>"),
                _ => String::new(),
            };
            let radius = if radio { "50%" } else { "0" };
            let _ = write!(out, "<div data-act=\"toggle\" style=\"position:absolute;inset:0;display:flex;align-items:center;gap:{}px;font-size:{font}px;{FONT};cursor:pointer\"><span style=\"flex:none;width:{size}px;height:{size}px;box-sizing:border-box;border:1px solid #333;border-radius:{radius};background:#fff;display:flex\">{mark}</span><span>{caption}</span></div>", 4.0 * zoom);
        }
        "List" => {
            let row = 15.0 * zoom;
            let _ = write!(out, "<div style=\"position:absolute;inset:0;box-sizing:border-box;border:{}px solid #000;background:#fff;overflow:hidden;font-size:{font}px;{FONT}\">", (2.0 * zoom).round().max(1.0));
            for (i, item) in c.items.iter().enumerate() {
                let on = c.chosen.map_or(c.selected == Some(i), |chosen| chosen.contains(&(i as u32 + 1)));
                let _ = write!(out, "<div data-act=\"item\" data-index=\"{i}\" style=\"height:{row}px;line-height:{row}px;padding:0 {}px;{}cursor:pointer\">{}</div>", 2.0 * zoom, if on { "background:#0078D7;color:#fff;" } else { "" }, escape(item));
            }
            out.push_str("</div>");
        }
        "Drop" => {
            let text = c.selected.and_then(|i| c.items.get(i)).map(|t| escape(t)).unwrap_or_default();
            let arrow = (19.0 * zoom).min(w / 2.0);
            let _ = write!(out, "<div style=\"position:absolute;inset:0;box-sizing:border-box;border:1px solid #ADADAD;background:#fff;display:flex;align-items:center;font-size:{font}px;{FONT}\"><span style=\"flex:1;padding:0 {}px;overflow:hidden\">{text}</span><span data-act=\"select\" style=\"flex:none;width:{arrow}px;height:100%;box-sizing:border-box;{FACE};display:flex;align-items:center;justify-content:center;color:#000;cursor:pointer\">&#9660;</span></div>", 2.0 * zoom);
        }
        "Scroll" | "Spin" => {
            let horizontal = if c.kind == "Spin" { false } else { c.horizontal };
            let (less, more) = if horizontal { ("&#9664;", "&#9654;") } else { ("&#9650;", "&#9660;") };
            let button = if horizontal { h.min(w / 2.0) } else { w.min(h / 2.0) };
            let part = |act: &str, glyph: &str, style: &str| {
                format!("<div data-act=\"{act}\" style=\"position:absolute;{style};box-sizing:border-box;{FACE};display:flex;align-items:center;justify-content:center;font-size:{}px;color:#000;cursor:pointer\">{glyph}</div>", 8.0 * zoom)
            };
            let _ = write!(out, "<div data-act=\"track\" style=\"position:absolute;inset:0;background:#F0F0F0\"></div>");
            // A spinner's up arrow raises its value; a scroll bar's first arrow lowers it.
            let (first, second) = if c.kind == "Spin" { ("inc", "dec") } else { ("dec", "inc") };
            if horizontal {
                out.push_str(&part(first, less, &format!("left:0;top:0;width:{button}px;height:100%")));
                out.push_str(&part(second, more, &format!("right:0;top:0;width:{button}px;height:100%")));
            } else {
                out.push_str(&part(first, less, &format!("left:0;top:0;width:100%;height:{button}px")));
                out.push_str(&part(second, more, &format!("left:0;bottom:0;width:100%;height:{button}px")));
            }
            if c.kind == "Scroll" {
                let span = c.max.saturating_sub(c.min).max(1) as f64;
                let at = (c.value.saturating_sub(c.min) as f64 / span).clamp(0.0, 1.0);
                let track = if horizontal { w - 2.0 * button } else { h - 2.0 * button };
                let thumb = (track / 6.0).max(8.0 * zoom).min(track.max(0.0));
                let offset = button + at * (track - thumb).max(0.0);
                let style = if horizontal {
                    format!("left:{offset}px;top:1px;width:{thumb}px;bottom:1px")
                } else {
                    format!("top:{offset}px;left:1px;height:{thumb}px;right:1px")
                };
                let _ = write!(out, "<div data-act=\"thumb\" style=\"position:absolute;{style};background:#C2C3C9\"></div>");
            }
        }
        "GBox" => {
            let _ = write!(out, "<div style=\"position:absolute;left:0;right:0;bottom:0;top:{}px;border:1px solid #000\"></div><span style=\"position:absolute;left:{}px;top:0;padding:0 {}px;background:#fff;font-size:{font}px;{FONT}\">{caption}</span>", font / 2.0, 6.0 * zoom, 2.0 * zoom);
        }
        "Label" => {
            let _ = write!(out, "<div style=\"position:absolute;inset:0;font-size:{font}px;{FONT}\">{caption}</div>");
        }
        _ => {
            let _ = write!(out, "<div style=\"position:absolute;inset:0;box-sizing:border-box;border:1px solid #ADADAD;font-size:{font}px;{FONT}\">{caption}</div>");
        }
    }
    if c.disabled {
        return format!("<div style=\"position:absolute;inset:0;filter:grayscale(1);opacity:.55;pointer-events:none\">{out}</div>");
    }
    out
}
