//! What this build says of itself to its updates (`calc-update`): the product, its build number, the site and the keys.
//!
//! Only a build that was packaged for people updates itself: the packaging gives the number (`DNACALC_BUILD`), and the
//! page is inside. A trial of the whole way, on a computer of the project, is built with a key and a site of its own
//! (`DNACALC_TRIAL_UPDATE_KEY`, `DNACALC_TRIAL_UPDATE_SITE`); `cargo xtask package update` refuses to publish such a build.
use calc_update::{Program, finish};

const KEYS: &str = include_str!("../update-keys.txt");
const SITE: &str = "https://dnacalc.com/updates/";
/// Where a person gets DNA Calc without its updates.
pub const PAGE: &str = "https://dnacalc.com/";

const PRODUCT: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("dna-calc-windows-x64")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("dna-calc-linux-x64")
} else {
    None
};

/// Read by `cargo xtask package update` from the finished file: the version and the build that it carries, and whether it
/// is a trial's.
#[used]
static IDENTITY: &str = concat!(
    "\ndna-update-identity version=", env!("CARGO_PKG_VERSION"), " build=", env!("DNACALC_BUILD_NUMBER"),
    " trial=", env!("DNACALC_TRIAL"), "\n"
);

/// This program for its updates, or `None` where it does not update itself.
pub fn program() -> Option<Program> {
    std::hint::black_box(IDENTITY);
    let build = env!("DNACALC_BUILD_NUMBER").parse().ok().filter(|build| *build > 0)?;
    let trial = option_env!("DNACALC_TRIAL_UPDATE_KEY").zip(option_env!("DNACALC_TRIAL_UPDATE_SITE"));
    let (keys, site) = trial.unwrap_or((KEYS, SITE));
    let keys: Vec<String> = keys.lines().map(str::trim).filter(|key| !key.is_empty() && !key.starts_with('#')).map(str::to_owned).collect();
    let product = PRODUCT.filter(|_| !keys.is_empty())?;
    Some(Program { product: product.to_owned(), build, keys, site: format!("{site}{product}/") })
}

/// `--finish-update`: this program was prepared as an update and takes the installed one's place. `None` for any other start.
pub fn finishes(args: &[String]) -> Option<Result<(), String>> {
    let (first, rest) = args.split_first().filter(|(first, _)| *first == finish::ARGUMENT)?;
    let done = program().ok_or_else(|| format!("{first}: this build does not update itself")).and_then(|program| finish::run(program, rest));
    Some(done.map(drop))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: a build that nobody packaged leaves the installation alone.
    #[test]
    fn an_everyday_build_does_not_update_itself() {
        assert!(program().is_none());
        assert!(finishes(&["Book.xlsx".to_owned()]).is_none());
        assert!(finishes(&[finish::ARGUMENT.to_owned()]).unwrap().is_err());
    }
}
