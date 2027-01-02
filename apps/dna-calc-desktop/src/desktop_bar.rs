//! The title bar that an Omarchy theme gives the desktop's windows, for the one DNA Calc draws itself.
//!
//! It stands in the theme's `theme.toml` as `[windows.titlebar]` (omacom/omarchy, docs/theming.md). Omarchy's own bar has a
//! title and buttons. Ours also has commands in it and is higher, so it takes the colors, the picture, the font and the
//! buttons, and keeps its height and order.
use calc_platform_desktop::base64;
use dna_strand::{Rgb, contrast_ratio, mix, readable};
use serde_json::{Value as Json, json};
use std::path::{Component, Path};

/// A larger picture is left out.
const MOST_BYTES: u64 = 256 << 10;

/// What the page's bar wears: custom properties, and the buttons from the outside in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    pub style: String,
    /// Text stands on a plate, because the picture is too busy for it.
    pub plate: bool,
    pub buttons: Json,
}

/// The buttons of Omarchy's own bar, where a theme names none.
pub fn plain_buttons() -> Json {
    json!(["close", "tile", "maximize", "minimize"].map(|action| json!({ "action": action, "side": "right", "size": 20 })))
}

impl Bar {
    /// The bar of the theme in this folder, or `None` where the theme has none of its own.
    pub fn read(theme: &Path) -> Option<Self> {
        let file = std::fs::read_to_string(theme.join("theme.toml")).ok()?;
        let file: toml::Table = file.parse().inspect_err(|why| eprintln!("dna-calc-desktop: theme.toml: {why}")).ok()?;
        let bar = file.get("windows")?.get("titlebar")?.as_table()?;
        let color = |name: &str| bar.get(name)?.as_str().and_then(crate::desktop_shell::color);
        let file_of = |of: &toml::Table, name: &str, fills| of.get(name)?.as_str().and_then(|name| picture(theme, name, fills));
        let picture = |of: &toml::Table, name: &str| file_of(of, name, false);

        let ground = color("color")?;
        // With a plate, the text stands on it and not on the bar's picture.
        let plate = color("text_plate");
        let under = plate.unwrap_or(ground);
        let dark = contrast_ratio(Rgb { r: 255, g: 255, b: 255 }, under) >= contrast_ratio(Rgb { r: 0, g: 0, b: 0 }, under);
        let ink = readable(color("text_color").unwrap_or(if dark { Rgb { r: 255, g: 255, b: 255 } } else { Rgb { r: 0, g: 0, b: 0 } }), &[under], 4.5, dark);
        let quiet = color("text_color_inactive").unwrap_or_else(|| mix(ink, under, 0.4));

        let mut style = String::new();
        let mut set = |name: &str, value: &str| style.push_str(&format!("  --dna-bar{name}: {value};\n"));
        set("", &under.to_hex());
        set("-2", &mix(under, ink, 0.1).to_hex());
        set("-blend", if dark { "lighten" } else { "darken" });
        set("-ground", &ground.to_hex());
        set("-ground-away", &color("color_inactive").unwrap_or(ground).to_hex());
        set("-ink", &ink.to_hex());
        set("-ink-away", &quiet.to_hex());
        // A picture for the whole bar is as high as the bar. In the free room alone its lines keep their own thickness.
        let image = file_of(bar, "image", plate.is_none());
        if let Some(image) = &image {
            set("-image", &format!("url(\"{image}\")"));
        }
        if let Some(image) = file_of(bar, "image_inactive", plate.is_none()).or(image) {
            set("-image-away", &format!("url(\"{image}\")"));
        }
        let font = bar.get("font").and_then(|font| font.as_str());
        if let Some(font) = font.filter(|font| crate::desktop_shell::is_family(font)) {
            set("-font", &format!("\"{font}\""));
        }

        const ACTIONS: [&str; 6] = ["close", "tile", "maximize", "minimize", "front", "back"];
        let buttons = bar.get("buttons").and_then(|buttons| buttons.as_array()).map(|buttons| {
            let button = |button: &toml::Value| {
                let button = button.as_table()?;
                let action = button.get("action")?.as_str().filter(|action| ACTIONS.contains(action))?;
                let side = button.get("side").and_then(|side| side.as_str()).filter(|side| *side == "left").unwrap_or("right");
                let size = button.get("size").and_then(|size| size.as_integer()).unwrap_or(20).clamp(8, 32);
                Some(json!({
                    "action": action, "side": side, "size": size, "image": picture(button, "image"),
                    "away": picture(button, "image_inactive"), "under": picture(button, "image_hover"),
                }))
            };
            Json::Array(buttons.iter().take(8).filter_map(button).collect())
        });
        Some(Self { style, plate: plate.is_some(), buttons: buttons.unwrap_or_else(plain_buttons) })
    }
}

/// A picture of the theme as an address that holds it. It is drawn as a background, where an SVG runs no scripts and loads
/// nothing. One that `fills` its place is stretched to it, where an SVG by itself keeps its shape.
fn picture(theme: &Path, name: &str, fills: bool) -> Option<String> {
    let kind = match name.rsplit_once('.')?.1 {
        "svg" => "svg+xml",
        "png" => "png",
        _ => return None,
    };
    // In the theme's folder, as Omarchy asks.
    if !Path::new(name).components().all(|part| matches!(part, Component::Normal(_))) {
        return None;
    }
    let path = theme.join(name);
    if std::fs::metadata(&path).ok()?.len() > MOST_BYTES {
        return None;
    }
    let mut picture = std::fs::read(path).ok()?;
    if fills && kind == "svg+xml"
        && let Ok(text) = std::str::from_utf8(&picture)
        && !text.contains("preserveAspectRatio")
    {
        picture = text.replacen("<svg", "<svg preserveAspectRatio=\"none\"", 1).into_bytes();
    }
    Some(format!("data:image/{kind};base64,{}", base64(&picture)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(name: &str, text: &str) -> Option<Bar> {
        let folder = std::env::temp_dir().join(format!("dnacalc-bar-{name}-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("titlebar")).unwrap();
        std::fs::write(folder.join("titlebar/bar.svg"), "<svg/>").unwrap();
        std::fs::write(folder.join("theme.toml"), text).unwrap();
        let bar = Bar::read(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        bar
    }

    #[test]
    fn the_themes_colors_picture_and_buttons_are_taken() {
        let bar = bar("full", "[windows.titlebar]\ncolor = \"#000080\"\ntext_color = \"#ffffff\"\nimage = \"titlebar/bar.svg\"\nfont = \"Liberation Sans\"\n\
            buttons = [\n  { action = \"close\", side = \"left\", size = 16, image = \"titlebar/bar.svg\" },\n  { action = \"rm\" },\n]\n").unwrap();
        for line in ["--dna-bar: #000080;", "--dna-bar-ink: #FFFFFF;", &format!("--dna-bar-image: url(\"data:image/svg+xml;base64,{}\");", base64(b"<svg preserveAspectRatio=\"none\"/>")),
            "--dna-bar-image-away: url(", "--dna-bar-font: \"Liberation Sans\";"] {
            assert!(bar.style.contains(line), "{line}\n{}", bar.style);
        }
        assert!(!bar.plate);
        let buttons = bar.buttons.as_array().unwrap();
        assert_eq!(buttons.len(), 1);
        assert_eq!((&buttons[0]["action"], &buttons[0]["side"], &buttons[0]["size"]), (&json!("close"), &json!("left"), &json!(16)));
    }

    #[test]
    fn text_that_does_not_read_is_changed_and_what_is_elsewhere_stays_there() {
        let bar = bar("poor", "[windows.titlebar]\ncolor = \"#cccccc\"\ntext_color = \"#dddddd\"\nimage = \"../../etc/secret.svg\"\n").unwrap();
        assert!(bar.style.contains("--dna-bar-ink: #"));
        assert!(!bar.style.contains("#DDDDDD") && !bar.style.contains("url("), "{}", bar.style);
        assert_eq!(bar.buttons, plain_buttons());
    }

    #[test]
    fn a_theme_without_a_bar_leaves_ours() {
        assert_eq!(bar("none", "[colors]\nbackground = \"#000000\"\n"), None);
    }
}
