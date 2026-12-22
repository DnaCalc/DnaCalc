//! The installation's own statement of what its windows show (`dna.deployment/1`): one file beside the program,
//! or one named when it starts. The page reads and checks the text; here it is only found and handed on.

use std::path::Path;

/// The file beside the executable. Whoever can write there installs the program, so it cannot be passed over.
pub const FILE: &str = "dnacalc-deployment.json";

/// The text of the deployment, or `None` where the installation has none.
pub fn read(named: Option<&Path>) -> Result<Option<String>, String> {
    let program = std::env::current_exe().map_err(|error| format!("cannot find the program's folder: {error}"))?;
    read_from(program.parent().unwrap_or(Path::new("")), named)
}

fn read_from(folder: &Path, named: Option<&Path>) -> Result<Option<String>, String> {
    let beside = folder.join(FILE);
    let text = |path: &Path| {
        let bytes = std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8", path.display()))
    };
    // A file that is there and cannot be read may be a lock, so it is an error and not an absence.
    let installed = beside.try_exists().map_err(|error| format!("cannot read {}: {error}", beside.display()))?;
    match (installed, named) {
        (true, Some(_)) => Err(format!("this installation has its own {FILE}; --deployment cannot replace it")),
        (true, None) => text(&beside).map(Some),
        (false, Some(path)) => text(path).map(Some),
        (false, None) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: reads files.
    #[test]
    fn the_installations_own_file_cannot_be_passed_over() {
        let folder = std::env::temp_dir().join(format!("dnacalc-deployment-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let named = folder.join("named.json");
        assert_eq!(read_from(&folder, None), Ok(None));
        assert!(read_from(&folder, Some(&named)).unwrap_err().starts_with("cannot read "));
        std::fs::write(&named, "named").unwrap();
        assert_eq!(read_from(&folder, Some(&named)), Ok(Some("named".into())));
        std::fs::write(folder.join(FILE), "installed").unwrap();
        assert_eq!(read_from(&folder, None), Ok(Some("installed".into())));
        assert!(read_from(&folder, Some(&named)).unwrap_err().contains("cannot replace it"));
        std::fs::write(folder.join(FILE), [0xFF]).unwrap();
        assert!(read_from(&folder, None).unwrap_err().ends_with("is not UTF-8"));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
