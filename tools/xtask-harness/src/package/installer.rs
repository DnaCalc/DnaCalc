//! Linux wixl packaging of the same folders the portable package command assembles.
use super::*;
use std::ffi::OsStr;

const PRODUCTS: [(&str, &str, &str); 2] = [
    (CALC_FOLDER, "dna-calc", "calc_files"),
    (FOLDER, "dna-onecalc", "files"),
];

pub(super) fn run(raw: &[String]) -> ExitCode {
    match execute(raw) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("INSTALLER PACKAGE failed: {why}\n{USAGE}");
            ExitCode::from(1)
        }
    }
}

fn execute(raw: &[String]) -> Result<(), String> {
    let mut package_dir = None;
    let mut out = None;
    let mut wixl = std::env::var_os("WIXL").unwrap_or_else(|| "wixl".into());
    let mut args = raw.iter();
    while let Some(arg) = args.next() {
        let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
        match arg.as_str() {
            "--package" => package_dir = Some(PathBuf::from(value)),
            "--out" => out = Some(PathBuf::from(value)),
            "--wixl" => wixl = value.into(),
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let ws = Workspace::load(&cwd)?;
    super::own_identity(&ws.root)?;
    let out = out.unwrap_or_else(|| ws.root.join("target/windows-msi"));
    let package_dir = match package_dir {
        Some(path) => path,
        None => {
            let path = ws.root.join("target/onecalc-package");
            package(&ws, &path, false, true, false, None, None)?;
            path
        }
    };
    let package_dir = package_dir.canonicalize().map_err(|e| e.to_string())?;
    let manifest_bytes = fs::read(package_dir.join("package-manifest.json"))
        .map_err(|e| format!("package-manifest.json: {e}"))?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes).map_err(|e| e.to_string())?;
    let (release, commit) = identity(&manifest)?;
    // Every build is its own product: ProductVersion MAJOR.MINOR.PATCH.BUILD, BUILD the number of
    // commits up to the package's commit, and a ProductCode derived from it. MSI compares only the
    // first three fields, so the .wxs MajorUpgrade allows same-version upgrades: a build removes any
    // other build of the same release (and older releases) and installs plainly, with no REINSTALL
    // and no elevation (dc-75bbr). A later release (0.2.0 over 0.1.0.x) still sorts above.
    let hash = commit.strip_suffix("+uncommitted").unwrap_or(&commit);
    let count = cargo::git(&ws.root, &["rev-list", "--count", hash])
        .map_err(|e| format!("build number of {hash} (pull that commit first): {e}"))?;
    let version = msi_version(&release, count.trim())?;
    // Validate every payload before producing either MSI. The manifest is also the signing handoff.
    for (folder, _, field) in PRODUCTS {
        verify_payload(&package_dir.join(folder), &manifest[field], folder)?;
    }
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let out = out.canonicalize().map_err(|e| e.to_string())?;
    let mut artifacts = Vec::new();
    let mut products = Vec::new();
    for (folder, source, _) in PRODUCTS {
        let name = super::windows_package_name(folder, &version, "msi");
        let code = product_code(folder, &version);
        let source_file = ws.root.join(format!("deploy/windows/{source}.wxs"));
        let extra = if folder == CALC_FOLDER { extra_names(&manifest["calc_files"]) } else { Vec::new() };
        // The folder's files beyond those that the source names are added to a copy of it.
        let copy = out.join(format!("{source}.wxs"));
        let fork = calc_identity::THIS != calc_identity::OURS;
        let main_folder = if fork { calc_identity::THIS.windows_folder } else { places::MAIN };
        let mut whole = String::new();
        if !extra.is_empty() || fork {
            whole = fs::read_to_string(&source_file).map_err(|e| e.to_string())?;
            if !extra.is_empty() {
                whole = with_extra_files(&whole, &extra)?;
            }
            if fork {
                whole = of_a_fork(&whole, &calc_identity::THIS);
            }
            fs::write(&copy, &whole).map_err(|e| e.to_string())?;
        }
        let mut screens = ws.root.join(SCREENS);
        if fork {
            let whole = fs::read_to_string(&screens).map_err(|e| e.to_string())?;
            screens = out.join("screens.wxs");
            fs::write(&screens, of_a_fork(&whole, &calc_identity::THIS)).map_err(|e| e.to_string())?;
        }
        let built = cargo::output(
            Command::new(&wixl)
                .current_dir(&ws.root)
                .args([
                    "-a",
                    "x64",
                    "-D",
                    &format!("Version={version}"),
                    "-D",
                    &format!("Commit={commit}"),
                ])
                .args(["-D", &format!("ProductCode={code}"), "-D", &format!("Folder={main_folder}")])
                .arg("-D")
                .arg(format!("Src={}", package_dir.join(folder).display()))
                .arg("-D")
                .arg(format!(
                    "Icon=apps/{source}-desktop/icon/{}.ico",
                    if source == "dna-calc" {
                        "calc"
                    } else {
                        "onecalc"
                    }
                ))
                .arg("-o")
                .arg(out.join(&name))
                .arg(if extra.is_empty() && !fork { &source_file } else { &copy })
                .args(if folder == CALC_FOLDER { vec![OsStr::new("--ext"), OsStr::new("ui"), screens.as_os_str()] } else { Vec::new() }),
        )?;
        let _ = fs::remove_file(&copy);
        if fork {
            let _ = fs::remove_file(&screens);
        }
        if !built.status.success() {
            return Err(format!("wixl {folder}: {}", cargo::text(&built.stderr)));
        }
        if !built.stderr.is_empty() {
            eprintln!("{}", cargo::text(&built.stderr));
        }
        if !extra.is_empty() {
            remove_what_updates_added(&wixl, &out.join(&name), &extra)?;
            put_upgrades_in_order(&wixl, &out.join(&name), &whole)?;
        }
        if folder == CALC_FOLDER {
            leave_out_wixls_own(&wixl, &out.join(&name))?;
        }
        keep_the_old_until_the_new_is_in(&wixl, &out.join(&name))?;
        artifacts.push(record_file(&out, &name)?);
        products.push(json!({"folder": folder, "msi": name, "product_code": code}));
    }
    fs::write(
        out.join("Install.ps1"),
        include_str!("../../../../deploy/windows/Install.ps1"),
    )
    .map_err(|e| e.to_string())?;
    artifacts.push(record_file(&out, "Install.ps1")?);
    let record = json!({
        "version": version, "release": release, "source_version": manifest["version"], "commit": commit, "target": WINDOWS_TARGET,
        "signed": false, "products": products, "artifacts": artifacts,
        "package_manifest_sha256": calc_verdict::sha256_hex(&manifest_bytes),
        "inputs": {FOLDER: manifest["files"], CALC_FOLDER: manifest["calc_files"]},
    });
    fs::write(
        out.join("installer-manifest.json"),
        serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    artifacts.push(record_file(&out, "installer-manifest.json")?);
    let sums = artifacts
        .iter()
        .map(|row| {
            format!(
                "{}  {}\n",
                row["sha256"].as_str().unwrap(),
                row["name"].as_str().unwrap()
            )
        })
        .collect::<String>();
    fs::write(out.join("SHA256SUMS"), sums).map_err(|e| e.to_string())?;
    for row in artifacts {
        println!(
            "INSTALLER PACKAGE {}: {} bytes sha256 {}",
            row["name"], row["bytes"], row["sha256"]
        );
    }
    println!("INSTALLER PACKAGE unsigned artifacts: {}", out.display());
    Ok(())
}

fn identity(manifest: &Value) -> Result<(String, String), String> {
    if manifest["target"] != WINDOWS_TARGET || manifest["profile"] != "release" {
        return Err("installer needs a release x86_64-pc-windows-msvc package".into());
    }
    let version = manifest["version"]
        .as_str()
        .ok_or("manifest has no version")?;
    // MSI compares three numeric fields only; preserve the full version in the provenance record.
    let numeric = version.split(['-', '+']).next().unwrap_or("");
    let fields = numeric
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "version must begin with MAJOR.MINOR.PATCH")?;
    if fields.len() != 3 || fields[0] > 255 || fields[1] > 255 || fields[2] > 65535 {
        return Err("MSI version limits: MAJOR <= 255, MINOR <= 255, PATCH <= 65535".into());
    }
    let commit = manifest["commit"]
        .as_str()
        .ok_or("manifest has no commit")?;
    let hash = commit.strip_suffix("+uncommitted").unwrap_or(commit);
    if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("manifest commit must be a full git hash (optionally +uncommitted)".into());
    }
    Ok((
        fields
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join("."),
        commit.to_owned(),
    ))
}

/// The four-field MSI ProductVersion: the release's three fields and the commit count as the build.
fn msi_version(release: &str, count: &str) -> Result<String, String> {
    let build = count
        .parse::<u32>()
        .ok()
        .filter(|n| (1..=65535).contains(n))
        .ok_or_else(|| format!("build number {count:?} must be 1..=65535 (MSI field limit)"))?;
    Ok(format!("{release}.{build}"))
}

fn product_code(folder: &str, version: &str) -> String {
    // Stable product/build identity. A new build gets a new ProductCode; UpgradeCode stays fixed.
    guid_of(&calc_verdict::sha256_hex(format!("dnacalc-msi:{folder}:{version}").as_bytes()))
}

fn guid_of(hash: &str) -> String {
    format!(
        "{}-{}-8{}-a{}-{}",
        &hash[..8],
        &hash[8..12],
        &hash[13..16],
        &hash[17..20],
        &hash[20..32]
    )
    .to_uppercase()
}

/// The windows of DNA Calc's installer.
const SCREENS: &str = "deploy/windows/screens/screens.wxs";

const BASE: [&str; 4] = [CALC_EXE, "XLCALL32.DLL", "README.txt", "LICENSE"];

/// DNA Calc IDE installed on its own, by its own installer. DNA Calc's brings the IDE too and takes that one's place.
const IDE_ALONE: &str = "EAC504F9-6564-471A-9C0F-CEE5EA919EFF";

/// A file that comes with the IDE: CalcVBA's programs, and all of the IDE's own folder.
fn is_extra(name: &str) -> bool {
    macro_tool_files().iter().any(|tool| tool == name)
        || name.strip_prefix(places::IDE).and_then(|rest| rest.strip_prefix('/')).is_some_and(calc_update::release::can_be_a_file)
}

fn extra_names(rows: &Value) -> Vec<String> {
    let names = rows.as_array().into_iter().flatten().filter_map(|row| row["name"].as_str());
    names.filter(|name| !BASE.contains(name) && ![CLOCK, UNCERTAIN].contains(name)).map(str::to_owned).collect()
}

/// The folders that hold `names`, each after the one it is in; the program's own is "".
fn folders_of(names: &[String]) -> Vec<&str> {
    let mut folders: Vec<_> = names.iter().flat_map(|name| name.match_indices('/').map(|(at, _)| &name[..at])).collect();
    folders.push("");
    folders.sort_unstable();
    folders.dedup();
    folders
}

fn folder_id(folders: &[&str], folder: &str) -> String {
    match folders.iter().position(|known| *known == folder) {
        Some(0) | None => "INSTALLDIR".to_owned(),
        Some(at) => format!("Extra{at}"),
    }
}

/// The installer's source with a component for each folder of `names`. The components' Guids come from the folders'
/// names, so that they stay the same from build to build.
fn with_extra_files(source: &str, names: &[String]) -> Result<String, String> {
    // A checkout on Windows may have its line endings.
    let source = &source.replace("\r\n", "\n");
    let folders = folders_of(names);
    let (mut directories, mut components, mut features) = (String::new(), String::new(), String::new());
    for (at, folder) in folders.iter().enumerate() {
        let id = folder_id(&folders, folder);
        if let Some((parent, own)) = folder.rsplit_once('/').or(Some(("", *folder)).filter(|_| at > 0)) {
            let parent = folder_id(&folders, parent);
            directories += &format!("    <DirectoryRef Id=\"{parent}\"><Directory Id=\"{id}\" Name=\"{own}\" /></DirectoryRef>\n");
        }
        if !names.iter().any(|name| name.rsplit_once('/').map_or("", |(within, _)| within) == *folder) {
            continue;
        }
        let hash = calc_verdict::sha256_hex(format!("dnacalc-msi-component:{}/{folder}", places::MAIN).as_bytes());
        let guid = guid_of(&hash);
        components += &format!("    <DirectoryRef Id=\"{id}\"><Component Id=\"Files{at}\" Guid=\"{guid}\">\n");
        for (file, name) in names.iter().enumerate() {
            let (within, own) = name.rsplit_once('/').unwrap_or(("", name));
            if within == *folder {
                components += &format!("      <File Id=\"Extra_{file}\" Name=\"{own}\" Source=\"$(var.Src)/{name}\" />\n");
            }
        }
        if at > 0 {
            components += &format!("      <RemoveFolder Id=\"Remove{at}\" On=\"uninstall\" />\n");
        }
        components += &format!(
            "      <RegistryValue Root=\"HKCU\" Key=\"Software\\DNA Calc\\DNA Calc\" Name=\"Files{at}\" Type=\"integer\" Value=\"1\" KeyPath=\"yes\" />\n    </Component></DirectoryRef>\n"
        );
        features += &format!("      <ComponentRef Id=\"Files{at}\" />\n");
    }
    let mut replaces = String::new();
    let ide = folder_id(&folders, places::IDE);
    let mut add = |id: &str, folder: &str, what: &str| {
        let guid = guid_of(&calc_verdict::sha256_hex(format!("dnacalc-msi-component:{}:{id}", places::MAIN).as_bytes()));
        components += &format!("    <DirectoryRef Id=\"{folder}\"><Component Id=\"{id}\" Guid=\"{guid}\">\n{what}    </Component></DirectoryRef>\n");
        features += &format!("      <ComponentRef Id=\"{id}\" />\n");
    };
    if names.iter().any(|name| *name == format!("{}/{IDE_EXE}", places::IDE)) {
        // Written after the installation of the IDE alone is removed, which takes this key with it.
        add("IdeKey", &ide, &format!(
            "      <RegistryValue Root=\"HKCU\" Key=\"Software\\DNA Calc\\IDE\" Name=\"InstallDir\" Type=\"string\" Value=\"[{ide}]\" KeyPath=\"yes\" />\n"
        ));
        replaces = format!(
            "    <Upgrade Id=\"{IDE_ALONE}\"><UpgradeVersion Minimum=\"0.0.0\" IncludeMinimum=\"yes\" Property=\"IDE_ALONE\" /></Upgrade>\n"
        );
        // For the windows' text.
        directories += "    <Property Id=\"WITH_IDE\" Value=\"1\" />\n";
    }
    if names.iter().any(|name| *name == format!("{}/{IDE_LOADER}", places::IDE)) {
        // The IDE on its own. Its loader looks for .NET first; without one there is nothing that can start alone.
        add("IdeShortcut", "ProgramMenuFolder", &format!(
            "      <Shortcut Id=\"IdeStartMenu\" Name=\"DNA Calc IDE\" Target=\"[{ide}]{IDE_LOADER}\" WorkingDirectory=\"{ide}\" />\n      \
             <RegistryValue Root=\"HKCU\" Key=\"Software\\DNA Calc\\DNA Calc\" Name=\"IdeShortcut\" Type=\"integer\" Value=\"1\" KeyPath=\"yes\" />\n"
        ));
    }
    let feature = "    <Feature Id=\"Main\" Level=\"1\">\n";
    let (before, after) = source.split_once(feature).ok_or("the installer's source has no feature Main")?;
    // Before `MajorUpgrade`, for `put_upgrades_in_order`.
    let major = "    <MajorUpgrade ";
    let (first, rest) = before.split_once(major).ok_or("the installer's source has no MajorUpgrade")?;
    Ok(format!("{first}{replaces}{major}{rest}{directories}{components}{feature}{features}{after}"))
}

/// The installer of a fork: its own name, and Guids made from ours and that name, the same from build to build. With ours it
/// would take the place of an installed DNA Calc. The clock add-in (DnaCalc.Clock) stays one for all, as models name it.
fn of_a_fork(source: &str, fork: &calc_identity::Identity) -> String {
    let mut text = String::new();
    let mut rest = source;
    while let Some((at, mark)) = [" Guid=\"", " UpgradeCode=\"", "<Upgrade Id=\""].iter().filter_map(|mark| rest.find(mark).map(|at| (at, mark))).min() {
        let (before, after) = rest.split_at(at + mark.len());
        let (guid, after) = after.split_once('"').unwrap_or((after, ""));
        let own = guid_of(&calc_verdict::sha256_hex(format!("{}:{guid}", fork.name).as_bytes()));
        text += &format!("{before}{own}\"");
        rest = after;
    }
    text += rest;
    let program = fork.com.prog_id.strip_suffix(".Application").unwrap_or(fork.com.prog_id);
    text.replace("Manufacturer=\"DNA Kode\"", &format!("Manufacturer=\"{}\"", fork.name))
        .replace("DnaCalc.Workbook", &format!("{program}.Workbook"))
        .replace("DNA OneCalc", &format!("{} OneCalc", fork.name))
        .replace("DNA Calc", fork.name)
}

/// An update can add files to the folders of the IDE and CalcVBA that the MSI does not know: uninstalling removes them too. wixl has no
/// word for this, so the rows are written into the finished MSI, by msibuild, which comes with it.
fn remove_what_updates_added(wixl: &OsStr, msi: &Path, names: &[String]) -> Result<(), String> {
    let folders = folders_of(names);
    let mut write = msi_tool(wixl, "msibuild");
    write.arg(msi);
    for (at, folder) in folders.iter().enumerate().skip(1) {
        if !names.iter().any(|name| name.rsplit_once('/').is_some_and(|(within, _)| within == *folder)) {
            continue;
        }
        let id = folder_id(&folders, folder);
        write.arg("-q").arg(format!(
            "INSERT INTO `RemoveFile` (`FileKey`,`Component_`,`FileName`,`DirProperty`,`InstallMode`) VALUES ('Added{at}','Files{at}','*.*','{id}',2)"
        ));
    }
    let done = cargo::output(&mut write)?;
    if done.status.success() { Ok(()) } else { Err(format!("msibuild: {}", cargo::text(&done.stderr))) }
}

/// Windows refuses a table whose rows are not in the order in which the file has their texts (error 2229). In the table Upgrade each
/// new row comes before the others, so the product that was written first goes in again. msiinfo does not show this; the trial
/// in Try-OneFolder.ps1 does.
fn put_upgrades_in_order(wixl: &OsStr, msi: &Path, source: &str) -> Result<(), String> {
    let Some(code) = source.split_once("<Upgrade Id=\"").and_then(|(_, rest)| rest.split('"').next()) else { return Ok(()) };
    let out = "DELETE FROM `Upgrade` WHERE `ActionProperty`='IDE_ALONE'";
    let back = format!("INSERT INTO `Upgrade` (`UpgradeCode`,`VersionMin`,`Attributes`,`ActionProperty`) VALUES ('{{{code}}}','0.0.0',256,'IDE_ALONE')");
    let done = cargo::output(msi_tool(wixl, "msibuild").arg(msi).args(["-q", out, "-q", &back]))?;
    if done.status.success() { Ok(()) } else { Err(format!("msibuild: {}", cargo::text(&done.stderr))) }
}

/// With its extension for windows wixl also adds a window and pictures of its own, which nothing here shows. msibuild takes
/// out the wrong rows when a DELETE fits several, so each one names a single row, and the controls are counted afterwards.
fn leave_out_wixls_own(wixl: &OsStr, msi: &Path) -> Result<(), String> {
    let mut write = msi_tool(wixl, "msibuild");
    write.arg(msi);
    for (table, controls) in [("ControlEvent", &["No", "Yes"][..]), ("Control", &["No", "Yes", "Text", "Icon"])] {
        for control in controls {
            let column = if table == "Control" { "Control" } else { "Control_" };
            write.arg("-q").arg(format!("DELETE FROM `{table}` WHERE `Dialog_`='CancelDlg' AND `{column}`='{control}'"));
        }
    }
    write.args(["-q", "DELETE FROM `Dialog` WHERE `Dialog`='CancelDlg'"]);
    for picture in ["Bmp_Banner", "Bmp_Dialog", "Bmp_New", "Bmp_Up", "Ico_Exclam", "Ico_Info"] {
        write.arg("-q").arg(format!("DELETE FROM `Binary` WHERE `Name`='WixUI_{picture}'"));
    }
    let done = cargo::output(&mut write)?;
    if !done.status.success() {
        return Err(format!("msibuild: {}", cargo::text(&done.stderr)));
    }
    for (table, tag) in [("Control", "<Control "), ("ControlEvent", "<Publish ")] {
        let rows = cargo::text(&cargo::output(msi_tool(wixl, "msiinfo").arg("export").arg(msi).arg(table))?.stdout).lines().skip(3).count();
        let wanted = include_str!("../../../../deploy/windows/screens/screens.wxs").matches(tag).count();
        if rows != wanted {
            return Err(format!("{}: {rows} rows in the table {table}, not the {wanted} of screens.wxs", msi.display()));
        }
    }
    Ok(())
}

/// A program of msitools: beside the wixl that was named by its path, else on the PATH.
fn msi_tool(wixl: &OsStr, name: &str) -> Command {
    let beside = Path::new(wixl).with_file_name(name);
    Command::new(if beside.is_file() { beside } else { name.into() })
}

/// wixl has the installed version removed before Windows Installer's transaction begins (1500), so an update that failed left no
/// DNA Calc at all. In the transaction the old version comes back. wixl has no word for this either.
fn keep_the_old_until_the_new_is_in(wixl: &OsStr, msi: &Path) -> Result<(), String> {
    const TABLE: &str = "InstallExecuteSequence";
    let sql = format!("UPDATE `{TABLE}` SET `Sequence`=1501 WHERE `Action`='RemoveExistingProducts'");
    let done = cargo::output(msi_tool(wixl, "msibuild").arg(msi).arg("-q").arg(sql))?;
    if !done.status.success() {
        return Err(format!("msibuild: {}", cargo::text(&done.stderr)));
    }
    let table = cargo::text(&cargo::output(msi_tool(wixl, "msiinfo").arg("export").arg(msi).arg(TABLE))?.stdout);
    if old_goes_in_the_transaction(&table) { Ok(()) } else { Err(format!("{}: a failed update would leave nothing installed", msi.display())) }
}

/// Whether the installed version is removed after the transaction has begun and before the first of the new one is written.
fn old_goes_in_the_transaction(table: &str) -> bool {
    let at = |action: &str| {
        let mut rows = table.lines().map(|row| row.trim_end().split('\t').collect::<Vec<_>>());
        rows.find(|row| row[0] == action).and_then(|row| row.last()?.parse::<u32>().ok())
    };
    let steps = ["InstallInitialize", "RemoveExistingProducts", "ProcessComponents"].map(at);
    steps.iter().all(Option::is_some) && steps.is_sorted_by(|one, next| one < next)
}

fn verify_payload(dir: &Path, rows: &Value, folder: &str) -> Result<(), String> {
    let mut expected = BASE.to_vec();
    if folder == FOLDER {
        expected.push(EXE);
    } else {
        expected.extend([CLOCK, UNCERTAIN]);
    }
    let rows = rows
        .as_array()
        .ok_or_else(|| format!("manifest has no payload for {folder}"))?;
    let mut names = Vec::new();
    for row in rows {
        let name = row["name"].as_str().ok_or("file has no name")?;
        let extra = folder == CALC_FOLDER && is_extra(name);
        if !(expected.contains(&name) || extra) || names.contains(&name) {
            return Err(format!("unexpected or duplicate {folder} payload: {name}"));
        }
        let actual = record_file(dir, name)?;
        if actual != *row {
            return Err(format!(
                "{folder}/{name} differs from package-manifest.json"
            ));
        }
        names.push(name);
    }
    let has = |name: &str| names.contains(&name);
    let tools = macro_tool_files();
    let macros = tools.iter().any(|tool| has(tool)) || names.iter().any(|name| name.contains('/'));
    if !expected.iter().all(|name| has(name))
        || macros && !(tools.iter().all(|tool| has(tool)) && has(&format!("{}/{IDE_EXE}", places::IDE)))
    {
        return Err(format!("incomplete {folder} payload"));
    }
    if read_folder(dir)?.len() != names.len() {
        return Err(format!("unlisted files in {folder}"));
    }
    Ok(())
}

fn record_file(dir: &Path, name: &str) -> Result<Value, String> {
    let bytes = fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
    Ok(json!({"name": name, "bytes": bytes.len(), "sha256": calc_verdict::sha256_hex(&bytes)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: it reads the installers' sources.
    #[test]
    fn a_forks_installer_leaves_an_installed_dna_calc_alone() {
        let fork = calc_identity::Identity {
            name: "Acme Calc",
            windows_folder: "AcmeCalc",
            com: calc_identity::Com { prog_id: "AcmeCalc.Application", ..calc_identity::OURS.com },
            ..calc_identity::OURS
        };
        let calc = include_str!("../../../../deploy/windows/dna-calc.wxs");
        let with_ide = with_extra_files(calc, &["IDE/CalcIDE.exe", "IDE/CalcIDE.Loader.exe"].map(str::to_owned)).unwrap();
        for source in [calc, &with_ide, include_str!("../../../../deploy/windows/dna-onecalc.wxs")] {
            let own = of_a_fork(source, &fork);
            let guids = |text: &str| -> Vec<String> {
                text.split(['"']).filter(|part| part.len() == 36 && part.matches('-').count() == 4).map(str::to_owned).collect()
            };
            assert_eq!(guids(source).len(), guids(&own).len());
            assert!(guids(source).len() > 2 && guids(source).iter().all(|guid| !own.contains(guid.as_str())));
            assert!(!own.contains("DNA Calc") && !own.contains("DnaCalc.Workbook") && !own.contains("\"DnaCalc\"") && !own.contains("DNA Kode") && own.contains("Name=\"Acme Calc"));
            assert_eq!(own, of_a_fork(source, &fork));
        }
    }

    /// Native-only: a component belongs to its folder. Who changes the main folder gives these two new Guids, here and in the source.
    #[test]
    fn the_components_belong_to_the_main_folder() {
        let source = include_str!("../../../../deploy/windows/dna-calc.wxs");
        let guid = |id: &str| source.split_once(&format!("<Component Id=\"{id}\" Guid=\"")).unwrap().1.split('"').next().unwrap();
        let now = (places::MAIN, guid("App"), guid("Clock"));
        assert_eq!(now, ("DnaCalc", "B3A0C1D4-52E7-4F0B-8C6E-1D9B7A2F4E31", "4E6F2B97-0A3C-4D15-9B82-C7D1E5A8F360"));
    }

    #[test]
    fn the_old_version_is_removed_in_the_transaction() {
        let table = |removed: u32| format!("Action\tCondition\tSequence\r\nInstallInitialize\t\t1500\r\nRemoveExistingProducts\t\t{removed}\r\nProcessComponents\t\t1600\r\n");
        assert!(old_goes_in_the_transaction(&table(1501)));
        assert!(!old_goes_in_the_transaction(&table(1401)), "as wixl writes it");
        assert!(!old_goes_in_the_transaction(&table(6601)));
        assert!(!old_goes_in_the_transaction(""));
    }

    /// Native-only: validates package provenance and the MSI's numeric limits before invoking wixl.
    #[test]
    fn manifest_identity_rejects_non_windows_and_invalid_versions() {
        let mut manifest = json!({"version": "0.1.1-dev+abc", "commit": "0123456789abcdef0123456789abcdef01234567", "target": WINDOWS_TARGET, "profile": "release"});
        assert_eq!(identity(&manifest).unwrap().0, "0.1.1");
        for bad in [
            "1.2",
            "1.2.3.4",
            "256.0.0",
            "0.256.0",
            "0.0.65536",
            "../x",
            "a.b.c",
        ] {
            manifest["version"] = json!(bad);
            assert!(identity(&manifest).is_err(), "{bad}");
        }
        manifest["version"] = json!("0.1.0");
        manifest["target"] = json!("x86_64-unknown-linux-gnu");
        assert!(identity(&manifest).is_err());
        manifest["target"] = json!(WINDOWS_TARGET);
        manifest["commit"] = json!("unknown");
        assert!(identity(&manifest).is_err());
    }

    /// Native-only: upgrades need distinct product identities and a stable identity on rebuild.
    #[test]
    fn product_identity_is_stable_and_separate_for_products_and_versions() {
        let code = product_code(FOLDER, "0.1.0.13935");
        assert_eq!(code, product_code(FOLDER, "0.1.0.13935"));
        assert_ne!(code, product_code(FOLDER, "0.1.0.13936"));
        assert_ne!(code, product_code(FOLDER, "0.1.1.13935"));
        assert_ne!(code, product_code(CALC_FOLDER, "0.1.0.13935"));
        assert_eq!(code.len(), 36);
        // The 2026-12-12 install (0.1.0, before builds had numbers) is a different product, so a
        // numbered build upgrades it instead of colliding with it.
        assert_eq!(
            product_code(CALC_FOLDER, "0.1.0"),
            "E7EA971F-9094-8F9D-AB9A-94E64F1A40DE"
        );
        assert_ne!(product_code(CALC_FOLDER, "0.1.0.13935"), product_code(CALC_FOLDER, "0.1.0"));
    }

    /// Native-only: each build gets its own four-field ProductVersion within MSI's limits.
    #[test]
    fn msi_version_appends_the_build_number() {
        assert_eq!(msi_version("0.1.0", "13935").unwrap(), "0.1.0.13935");
        for bad in ["0", "65536", "", "x", "-1"] {
            assert!(msi_version("0.1.0", bad).is_err(), "{bad}");
        }
    }

    /// Native-only: reads real staging files, detects tampering, missing and unlisted payloads.
    #[test]
    fn payload_must_match_the_manifest_exactly() {
        let dir =
            std::env::temp_dir().join(format!("dnacalc-installer-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut rows = Vec::new();
        for name in [CALC_EXE, "XLCALL32.DLL", CLOCK, UNCERTAIN, "README.txt", "LICENSE"] {
            fs::write(dir.join(name), name).unwrap();
            rows.push(record_file(&dir, name).unwrap());
        }
        let rows = json!(rows);
        verify_payload(&dir, &rows, CALC_FOLDER).unwrap();
        fs::write(dir.join("extra"), "unexpected").unwrap();
        assert!(verify_payload(&dir, &rows, CALC_FOLDER).is_err());
        fs::remove_file(dir.join("extra")).unwrap();
        fs::write(dir.join("LICENSE"), "changed").unwrap();
        assert!(verify_payload(&dir, &rows, CALC_FOLDER).is_err());
        fs::remove_file(dir.join("LICENSE")).unwrap();
        assert!(verify_payload(&dir, &rows, CALC_FOLDER).is_err());
        assert!(verify_payload(&dir, &json!([{ "name": "../outside" }]), CALC_FOLDER).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Native-only: the installer writes the entry by which Excel finds the clock, as the add-in itself does.
    #[test]
    fn the_installer_registers_the_clock_as_the_add_in_does() {
        let source = include_str!("../../../../deploy/windows/dna-calc.wxs");
        let add_in = include_str!("../../../../crates/calc-clock-addin/src/register.rs");
        let class = add_in.split_once("from_u128(0x").unwrap().1.split_once(')').unwrap().0.replace('_', "-").to_uppercase();
        assert_eq!(class.len(), 36);
        assert!([CLOCK, UNCERTAIN].iter().all(|name| source.contains(&format!("Name=\"{name}\""))));
        for entry in [
            format!("Key=\"Software\\Classes\\DnaCalc.Clock\\CLSID\" Type=\"string\" Value=\"{{{class}}}\""),
            format!("Key=\"Software\\Classes\\CLSID\\{{{class}}}\\InprocServer32\" Type=\"string\" Value=\"[INSTALLDIR]{CLOCK}\""),
            format!("Key=\"Software\\Classes\\CLSID\\{{{class}}}\\InprocServer32\" Name=\"ThreadingModel\" Type=\"string\" Value=\"Apartment\""),
        ] {
            assert!(source.contains(&entry), "{entry}");
        }
    }

    /// Native-only: the folders of the IDE and CalcVBA are in the source, with what belongs to the IDE.
    #[test]
    fn the_ide_gets_a_component_for_each_folder() {
        let names = ["IDE/CalcIDE.exe", "IDE/HotReload/net6/a.dll", "CalcVBA/calcvba-cli.exe"].map(str::to_owned);
        assert_eq!(folders_of(&names), ["", "CalcVBA", "IDE", "IDE/HotReload", "IDE/HotReload/net6"]);
        let source = include_str!("../../../../deploy/windows/dna-calc.wxs");
        let made = with_extra_files(source, &names).unwrap();
        assert!(made.contains("<DirectoryRef Id=\"Extra3\"><Directory Id=\"Extra4\" Name=\"net6\" />"), "{made}");
        assert!(made.contains("Name=\"a.dll\" Source=\"$(var.Src)/IDE/HotReload/net6/a.dll\""));
        assert_eq!(made.matches("<ComponentRef Id=\"Files").count(), 3, "a folder without files has none");
        assert_eq!(made, with_extra_files(source, &names).unwrap());
        assert!(made.contains("Key=\"Software\\DNA Calc\\IDE\" Name=\"InstallDir\" Type=\"string\" Value=\"[Extra2]\""), "{made}");
        assert!(made.find(&format!("<Upgrade Id=\"{IDE_ALONE}\">")).unwrap() < made.find("<MajorUpgrade").unwrap());
        assert!(!made.contains("IdeShortcut"), "without the loader the IDE has no Start menu entry");
        let made = with_extra_files(source, &["IDE/CalcIDE.Loader.exe".to_owned()]).unwrap();
        assert!(made.contains("Target=\"[Extra1]CalcIDE.Loader.exe\""), "{made}");
        assert!(!with_extra_files(source, &["CalcVBA/calcvba-cli.exe".to_owned()]).unwrap().contains(IDE_ALONE), "without the IDE its own installation stays");
        assert!(is_extra("IDE/a.dll") && !is_extra("IDE/../a.dll") && !is_extra("IDEOther/a.dll") && !is_extra("other.exe") && !is_extra("calcvba-cli.exe"));
    }
}
