//! Who a build is: its name, where its updates come from and its reports go, its folders, its COM class.
//!
//! DNA Calc may be forked. A fork with our identity would take our next release for its own update, send us reports about
//! its changes, and share settings and COM keys with an installed DNA Calc. So all of it stands in one value, [`THIS`], in
//! a file of its own (`this.rs`) that a fork changes. `cargo xtask package` refuses a build whose identity has [`faults`].
pub mod places;
mod this;
pub use this::THIS;

/// What makes a build one's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// The name people see: window titles, message boxes, the installer. Also the folder of the page's data on Windows and
    /// of the settings on a Mac.
    pub name: &'static str,
    /// The settings folder in `%LOCALAPPDATA%`.
    pub windows_folder: &'static str,
    /// The folder in `~/.config` and `~/.local/share` on Linux.
    pub linux_folder: &'static str,
    /// Where newer versions come from. `None`: this build never looks for one.
    pub updates: Option<Updates>,
    /// Where a person's report goes, by one POST of its text. `None`: this build doesn't offer to send one.
    pub reports: Option<&'static str>,
    pub com: Com,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Updates {
    /// The address, with a `/` at its end, below which each product has its folder (docs/architecture/APP_UPDATES.md).
    pub site: &'static str,
    /// Where a person gets a newer version by hand, when the program may not write to its own folder.
    pub page: &'static str,
    /// The public minisign keys, one per line; a line that starts with `#` is a comment.
    // Bytes, because the portable-package scan allows include_bytes! only.
    pub keys: &'static [u8],
}

/// The class that `CreateObject` makes, and its type library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Com {
    pub prog_id: &'static str,
    /// `prog_id` with a version.
    pub version_prog_id: &'static str,
    /// The class id, in braces and capitals.
    pub clsid: &'static str,
    /// The type library's id, in the same form.
    pub libid: &'static str,
}

/// DNA Calc's own identity. It is here, and not in `this.rs`, so that a fork's can be compared with it.
pub const OURS: Identity = Identity {
    name: "DNA Calc",
    windows_folder: "DnaCalc",
    linux_folder: "dnacalc",
    updates: Some(Updates {
        site: "https://dnacalc.com/updates/",
        page: "https://dnacalc.com/",
        keys: include_bytes!("../../../apps/dna-calc-desktop/update-keys.txt"),
    }),
    reports: Some("https://dnacalc.com/feedback"),
    com: Com {
        prog_id: "DnaCalc.Application",
        version_prog_id: "DnaCalc.Application.1",
        clsid: "{B363DB86-B412-4C60-91F2-9D538F75BB65}",
        libid: "{7C1E5A42-3D9B-4F60-A6B1-5E2D8C4F9A17}",
    },
};

impl Updates {
    pub fn keys(&self) -> Vec<String> {
        let lines = std::str::from_utf8(self.keys).expect("the update keys are text").lines().map(str::trim);
        lines.filter(|key| !key.is_empty() && !key.starts_with('#')).map(str::to_owned).collect()
    }
}

/// The host of an `https://` address, as a sentence names it.
pub fn host(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest)
}

/// The number of a GUID that is written with or without braces.
pub const fn guid(text: &str) -> u128 {
    let (bytes, mut at, mut digits, mut number) = (text.as_bytes(), 0, 0, 0u128);
    while at < bytes.len() {
        let digit = match bytes[at] {
            digit @ b'0'..=b'9' => digit - b'0',
            digit @ b'A'..=b'F' => digit - b'A' + 10,
            digit @ b'a'..=b'f' => digit - b'a' + 10,
            b'{' | b'}' | b'-' => {
                at += 1;
                continue;
            }
            _ => panic!("a GUID has hexadecimal digits, dashes and braces"),
        };
        number = (number << 4) | digit as u128;
        digits += 1;
        at += 1;
    }
    assert!(digits == 32, "a GUID has 32 digits");
    number
}

/// The owner in a GitHub address of a repository: `https://github.com/acme/dnacalc`, `git@github.com:acme/dnacalc.git`.
fn github_owner(repository: &str) -> Option<&str> {
    let (_, path) = repository.split_once("github.com").filter(|(before, _)| before.is_empty() || before.ends_with(['/', '@', '.']))?;
    path.trim_start_matches([':', '/']).split('/').next().filter(|owner| !owner.is_empty())
}

/// Why `of`, built from a clone of `repository`, may not be given to people. Empty for DNA Calc itself, for a clone from
/// a place that isn't at GitHub (our build machines have such), and for a fork with an identity that is wholly its own.
pub fn faults(of: &Identity, repository: Option<&str>) -> Vec<String> {
    if *of == OURS {
        let fork = repository.and_then(github_owner).filter(|owner| !owner.eq_ignore_ascii_case("DnaCalc"));
        return fork.into_iter().map(|owner| format!("this is {owner}'s fork, and it still says that it is DNA Calc")).collect();
    }
    let updates = |identity: &Identity| identity.updates.map(|updates| updates.site);
    let shared_key = of.updates.zip(OURS.updates).is_some_and(|(own, ours)| own.keys().iter().any(|key| ours.keys().contains(key)));
    let differs = |own: &str, ours: &str| !own.eq_ignore_ascii_case(ours);
    let mut faults = Vec::new();
    for (own, what) in [
        (differs(of.name, OURS.name), "name"),
        (differs(of.windows_folder, OURS.windows_folder), "windows_folder"),
        (differs(of.linux_folder, OURS.linux_folder), "linux_folder"),
        (of.updates.is_none() || updates(of) != updates(&OURS) && !shared_key, "updates"),
        (of.reports.is_none() || of.reports != OURS.reports, "reports"),
        (differs(of.com.prog_id, OURS.com.prog_id), "com.prog_id"),
        (differs(of.com.version_prog_id, OURS.com.version_prog_id), "com.version_prog_id"),
        (guid(of.com.clsid) != guid(OURS.com.clsid), "com.clsid"),
        (guid(of.com.libid) != guid(OURS.com.libid), "com.libid"),
    ] {
        if !own {
            faults.push(format!("{what} is still DNA Calc's"));
        }
    }
    if of.updates.is_some_and(|updates| updates.keys().is_empty()) {
        faults.push("updates has no key, so nothing it offers could be trusted".into());
    }
    faults
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORK: Identity = Identity {
        name: "Acme Calc",
        windows_folder: "AcmeCalc",
        linux_folder: "acmecalc",
        updates: None,
        reports: None,
        com: Com {
            prog_id: "AcmeCalc.Application",
            version_prog_id: "AcmeCalc.Application.1",
            clsid: "{11111111-2222-4333-8444-555555555555}",
            libid: "{11111111-2222-4333-8444-666666666666}",
        },
    };

    /// What installed copies of DNA Calc rely on. A change here cuts them off from their updates or their settings.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn our_own_identity_stays_what_it_was() {
        assert_eq!((OURS.name, OURS.windows_folder, OURS.linux_folder), ("DNA Calc", "DnaCalc", "dnacalc"));
        assert_eq!(OURS.reports, Some("https://dnacalc.com/feedback"));
        let updates = OURS.updates.unwrap();
        assert_eq!((updates.site, updates.page, updates.keys().len()), ("https://dnacalc.com/updates/", "https://dnacalc.com/", 2));
        assert_eq!(host(updates.site), "dnacalc.com");
        assert_eq!(guid(OURS.com.clsid), 0xb363db86_b412_4c60_91f2_9d538f75bb65);
        assert_eq!(guid(OURS.com.libid), 0x7c1e5a42_3d9b_4f60_a6b1_5e2d8c4f9a17);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_fork_may_not_say_that_it_is_dna_calc() {
        for ours in [
            None,
            Some("/home/build/DnaCalc"),
            Some("https://github.com/DnaCalc/DnaCalc.git"),
            Some("https://github.com/dnacalc/dnacalc"),
            Some("git@github.com:DnaCalc/DnaCalc.git"),
            Some("http://proxy@127.0.0.1:4000/git/DnaCalc/DnaCalc"),
        ] {
            assert!(faults(&OURS, ours).is_empty(), "{ours:?}");
        }
        for fork in ["https://github.com/acme/DnaCalc", "https://token@github.com/acme/DnaCalc.git", "git@github.com:acme/x.git", "ssh://git@github.com/acme/x"] {
            assert_eq!(faults(&OURS, Some(fork)), ["this is acme's fork, and it still says that it is DNA Calc"], "{fork}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_forks_identity_is_wholly_its_own() {
        let from = Some("https://github.com/acme/DnaCalc");
        assert!(faults(&FORK, from).is_empty());
        assert_eq!(faults(&Identity { com: OURS.com, ..FORK }, from).len(), 4);
        assert_eq!(faults(&Identity { updates: OURS.updates, ..FORK }, from), ["updates is still DNA Calc's"]);
        let ours = OURS.updates.unwrap();
        assert_eq!(faults(&Identity { updates: Some(Updates { site: "https://acme.example/", ..ours }), ..FORK }, from), ["updates is still DNA Calc's"]);
        assert_eq!(faults(&Identity { updates: Some(Updates { site: "https://acme.example/", page: "https://acme.example/", keys: b"# none" }), ..FORK }, from).len(), 1);
        assert_eq!(faults(&Identity { name: "Acme Calc", ..OURS }, from).len(), 8);
    }
}
