//! `--register-com`, `--unregister-com` and `--com-status` (dc-aei0r, API_FACES.md section 3.3
//! mode 1): the per-user keys that let `CreateObject("DnaCalc.Application")` start this
//! executable. Only DNA Calc's own keys under `HKCU\Software\Classes` are written
//! (`calc_com_host::registration`); Excel's keys are never read or changed.
use calc_com_host::registration::{
    self as registration, HkcuClasses, MANIFEST_FILE, Manifest, TYPELIB_FILE,
};
use std::path::{Path, PathBuf};

/// Whether `arg` is one of the three registration commands.
pub fn is_command(arg: &str) -> bool {
    matches!(arg, "--register-com" | "--unregister-com" | "--com-status")
}

fn folder() -> PathBuf {
    registration::folder(&calc_platform_desktop::macro_security::default_folder())
}

fn register(exe: &Path) -> Result<Manifest, String> {
    let folder = folder();
    let (manifest, tlb) = (folder.join(MANIFEST_FILE), folder.join(TYPELIB_FILE));
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    calc_com_host::write_type_library(&tlb)?;
    let mut registry = HkcuClasses::OWN;
    registration::register(&mut registry, &HkcuClasses::OTHER, exe, &tlb, &manifest).inspect_err(|_| {
        let _ = std::fs::remove_file(&tlb);
    })
}

/// DNA Calc moved from `old` to `new`: where `CreateObject` is registered for the old one, it starts the new one.
pub fn follow_move(old: &Path, new: &Path) -> Result<(), String> {
    let registered = Manifest::load(&folder().join(MANIFEST_FILE));
    let same = |exe: &Path| exe.to_string_lossy().eq_ignore_ascii_case(&old.to_string_lossy());
    registered.filter(|registered| same(&registered.exe)).map_or(Ok(()), |_| register(new).map(drop))
}

/// Runs one registration command.
pub fn run(command: &str) -> Result<(), String> {
    let manifest = folder().join(MANIFEST_FILE);
    let mut registry = HkcuClasses::OWN;
    match command {
        "--register-com" => {
            // The constants the keys use are the ones the running class factory and the type
            // library carry: say so before writing anything.
            let (clsid, libid) = calc_com_host::identity();
            if clsid != registration::CLSID || libid != registration::LIBID {
                return Err(format!(
                    "the registration constants ({} {}) differ from the object model's ({clsid} {libid})",
                    registration::CLSID,
                    registration::LIBID
                ));
            }
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let written = register(&exe)?;
            println!(
                "registered {} (mode 1, per user): {} starts {}",
                registration::PROG_ID,
                registration::CLSID,
                written.exe.display()
            );
            println!("type library: {}", written.tlb.display());
            println!("manifest: {}", manifest.display());
            for root in &written.roots {
                println!("  HKCU\\{}\\{root}", registration::CLASSES);
            }
            Ok(())
        }
        "--unregister-com" => {
            let removed = registration::unregister(&mut registry, &HkcuClasses::OTHER, &manifest)?;
            if removed.is_empty() {
                println!("{} was not registered; nothing removed", registration::PROG_ID);
            }
            for root in &removed {
                println!("removed HKCU\\{}\\{root}", registration::CLASSES);
            }
            Ok(())
        }
        _ => {
            let (mode, lines) = registration::status(&registry, &manifest);
            for line in lines {
                println!("{line}");
            }
            // The exit code says whether mode 1 is in place.
            std::process::exit(if mode == 1 { 0 } else { 1 });
        }
    }
}
