//! A small picture of each view, for the Views menu: what the window looks like with it.

/// The size of a picture with its name below it, in points.
pub(crate) const SIZE: (f64, f64) = (84., 56.);

/// The icon of a menu entry that shows the picture of the view `id`.
pub fn icon(id: &str) -> String {
    format!("view:{id}")
}

/// The picture that [`icon`] names. A view we know nothing of, such as the person's own, is a window with parts.
pub(crate) fn of(icon: &str) -> Option<String> {
    let inside = match icon.strip_prefix("view:")? {
        "classic" | "grid-menus" => r##"<path d="M6 16h108M6 28h108M6 40h108M28 4v48M57 4v48M86 4v48" stroke="#318995" stroke-opacity=".6"/><rect x="57" y="28" width="29" height="12" fill="#3DB6CF"/>"##,
        "board" => r##"<rect x="12" y="10" width="28" height="36" rx="2" fill="#318995"/><rect x="46" y="10" width="28" height="22" rx="2" fill="#3DB6CF"/><rect x="80" y="10" width="28" height="30" rx="2" fill="#318995"/>"##,
        "notebook" => r##"<path d="M14 13h56M14 20h84M14 45h66" stroke="#318995" stroke-width="3"/><rect x="14" y="26" width="92" height="12" rx="2" fill="#3DB6CF"/>"##,
        "map" => r##"<path d="M30 28 60 15 90 28M30 28 60 42 90 28" stroke="#318995" fill="none" stroke-width="2"/><circle cx="30" cy="28" r="6.5" fill="#3DB6CF"/><circle cx="60" cy="15" r="6.5" fill="#318995"/><circle cx="60" cy="42" r="6.5" fill="#318995"/><circle cx="90" cy="28" r="6.5" fill="#FFB301"/>"##,
        "what-if" => r##"<path d="M12 46C40 46 46 12 60 12S80 46 108 46" stroke="#318995" fill="none" stroke-width="3"/><path d="M76 8v40" stroke="#FFB301" stroke-width="3"/>"##,
        "app" => r##"<rect x="14" y="10" width="42" height="8" rx="2" fill="#318995"/><rect x="14" y="24" width="42" height="8" rx="2" fill="#318995"/><rect x="14" y="38" width="42" height="8" rx="2" fill="#FFB301"/><path d="M68 46V30h9v16zM82 46V20h9v26zM96 46V11h9v35z" fill="#3DB6CF"/>"##,
        "forms" => r##"<rect x="12" y="10" width="22" height="36" rx="2" fill="#318995" fill-opacity=".45"/><rect x="42" y="10" width="64" height="36" rx="2" fill="none" stroke="#318995" stroke-width="2" stroke-dasharray="5 3"/><rect x="50" y="17" width="34" height="8" rx="2" fill="#3DB6CF"/><rect x="50" y="31" width="20" height="8" rx="2" fill="#FFB301"/>"##,
        _ => r##"<rect x="12" y="10" width="96" height="8" rx="2" fill="#318995"/><rect x="12" y="23" width="62" height="23" rx="2" fill="#3DB6CF"/><rect x="80" y="23" width="28" height="23" rx="2" fill="#318995" fill-opacity=".45"/>"##,
    };
    // The room for the name is the picture's lower part.
    Some(format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="112" viewBox="0 0 120 56"><rect x="5.5" y="3.5" width="109" height="49" rx="3" fill="none" stroke="#808080" stroke-opacity=".6"/>{inside}</svg>"##))
}
