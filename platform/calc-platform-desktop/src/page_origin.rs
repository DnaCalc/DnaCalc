//! The page's own origin, for the desktop bridge (dc-psyfa W1): the WebView2 host hands the
//! application only the messages its own page posts, and keeps the top-level view on that page.
//! Plain text rules, so they are tested on every platform; the WebView2 wiring is Windows-only.

/// The origin of `url` as WebView2 reports a message's source: `scheme://host[:port]`, in lower
/// case, with a scheme's default port dropped. A `blob:` URL has the origin of the URL inside it.
/// `None` for a URL with no host (`about:blank`, `data:`, `file:` paths).
pub fn origin_of(url: &str) -> Option<String> {
    let url = url.trim();
    let url = match url.get(..5) {
        Some(prefix) if prefix.eq_ignore_ascii_case("blob:") => &url[5..],
        _ => url,
    };
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') || authority.is_empty() {
        return None;
    }
    let authority = authority.to_ascii_lowercase();
    let authority = match (scheme.as_str(), authority.rsplit_once(':')) {
        ("https", Some((host, "443"))) | ("http", Some((host, "80"))) => host.to_owned(),
        _ => authority,
    };
    Some(format!("{scheme}://{authority}"))
}

/// Whether `url` (a message's source or a navigation's target) is on `origin`, the page's own.
pub fn same_origin(url: &str, origin: &str) -> bool {
    origin_of(url).is_some_and(|other| other == origin)
}

/// What the top-level view does with a navigation to `url` once the page is loaded from `origin`:
/// stay on the page's origin; anything else is cancelled, and an outside web or mail link is
/// handed to the person's default browser instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigation {
    Allow,
    OpenOutside,
    Cancel,
}

/// Whether `url` is one that the person's browser or mail program opens. The desktop starts a program for anything else.
pub fn is_web_address(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let named = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")).or_else(|| lower.strip_prefix("mailto:"));
    named.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/')) && !url.chars().any(char::is_control)
}

pub fn decide_navigation(url: &str, origin: Option<&str>) -> Navigation {
    let Some(origin) = origin else {
        return Navigation::Allow;
    };
    if same_origin(url, origin) {
        return Navigation::Allow;
    }
    if is_web_address(url.trim()) {
        Navigation::OpenOutside
    } else {
        Navigation::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_and_mail_addresses_leave_the_program() {
        for open in ["https://dnacalc.com/download", "HTTP://example.test", "mailto:a@example.test"] {
            assert!(is_web_address(open), "{open}");
        }
        for not in ["", "https://", "http:///x", "file:///C:/a.exe", "C:\\a.exe", "\\\\host\\a.exe", "ms-msdt:/id", "https://a.test/\r\nx"] {
            assert!(!is_web_address(not), "{not}");
        }
    }

    #[test]
    fn origins_are_compared_by_scheme_host_and_port() {
        assert_eq!(origin_of("https://dnacalc.app/index.html").as_deref(), Some("https://dnacalc.app"));
        assert_eq!(origin_of("HTTPS://DnaCalc.App:443/x").as_deref(), Some("https://dnacalc.app"));
        assert_eq!(origin_of("http://127.0.0.1:8123/?t=1").as_deref(), Some("http://127.0.0.1:8123"));
        assert_eq!(origin_of("blob:https://dnacalc.app/1234").as_deref(), Some("https://dnacalc.app"));
        for none in ["about:blank", "data:text/html,<p>", "file:///C:/x.html", "https://user@evil.test/", "javascript:1"] {
            assert_eq!(origin_of(none), None, "{none}");
        }
        let page = "https://dnacalc.app";
        assert!(same_origin("https://dnacalc.app/a?b#c", page));
        for other in [
            "https://dnacalc.app.evil.test/",
            "http://dnacalc.app/",
            "https://dnacalc.app:8443/",
            "file:///C:/Users/me/Downloads/page.html",
            "data:text/html,x",
        ] {
            assert!(!same_origin(other, page), "{other}");
        }
    }

    #[test]
    fn the_view_stays_on_the_page_and_sends_links_outside() {
        let page = Some("https://dnacalc.app");
        assert_eq!(decide_navigation("https://dnacalc.app/index.html", page), Navigation::Allow);
        assert_eq!(decide_navigation("https://example.com/", page), Navigation::OpenOutside);
        assert_eq!(decide_navigation("mailto:a@b.test", page), Navigation::OpenOutside);
        assert_eq!(decide_navigation("file:///C:/x.html", page), Navigation::Cancel);
        assert_eq!(decide_navigation("data:text/html,x", page), Navigation::Cancel);
        // Before the page has loaded, the app's own first navigation is allowed.
        assert_eq!(decide_navigation("https://dnacalc.app/", None), Navigation::Allow);
    }
}
