//! `cargo xtask package update`: what the site gives to installed DNA Calcs, so that they become this release
//! (docs/architecture/APP_UPDATES.md). It takes the finished files, signed where they are to be signed, and writes each one
//! packed, a patch from each earlier release, and the list. The owner signs the list; nothing here has a key.
//!
//! `cargo xtask package update-check` then does what an installed program will do, from a copy of an earlier release.
use super::*;
use calc_update::{Found, Kind, Place, Program, finish, patch, release};
use std::collections::BTreeMap;

pub(super) const USAGE: &str = "       cargo xtask package update --product <name> --new <folder of the program> --out <dir> [--old <folder of an earlier release>]... [--note <what is new>]... [--trial]\n       cargo xtask package update-check --product <name> --out <dir> --old <folder of an earlier release>... [--key <a trial's public key>]";

struct Options {
    product: String,
    new: Option<PathBuf>,
    out: PathBuf,
    old: Vec<PathBuf>,
    notes: Vec<String>,
    key: Option<String>,
    trial: bool,
}

pub(super) fn run(check: bool, raw: &[String]) -> ExitCode {
    let done = options(raw).and_then(|options| if check { try_all(&options) } else { make(&options) });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("UPDATE failed: {why}");
            ExitCode::from(1)
        }
    }
}

fn options(raw: &[String]) -> Result<Options, String> {
    let (mut product, mut new, mut out, mut old, mut notes, mut key, mut trial) = (None, None, None, vec![], vec![], None, false);
    let mut args = raw.iter();
    while let Some(arg) = args.next() {
        if arg == "--trial" {
            trial = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{arg} needs a value\n{USAGE}"))?;
        match arg.as_str() {
            "--product" => product = Some(value.clone()),
            "--new" => new = Some(PathBuf::from(value)),
            "--out" => out = Some(PathBuf::from(value)),
            "--old" => old.push(PathBuf::from(value)),
            "--note" => notes.push(value.clone()),
            "--key" => key = Some(value.clone()),
            _ => return Err(format!("unknown option {arg}\n{USAGE}")),
        }
    }
    let missing = || format!("it needs --product and --out\n{USAGE}");
    Ok(Options { product: product.ok_or_else(missing)?, new, out: out.ok_or_else(missing)?, old, notes, key, trial })
}

/// What DNA Calc was called at the site while it was installed in `Programs\DNA Calc` (docs/plan/ONE_FOLDER.md). Its last update
/// brings a program that leads people to the new installer, and none of the folders of the new place.
const BEFORE: &str = "dna-calc-windows-x64";

/// The program's file in the folder of a product.
fn program_of(product: &str) -> Result<&'static str, String> {
    match product {
        "dnacalc-windows-x64" | BEFORE => Ok(CALC_EXE),
        "dna-calc-linux-x64" => Ok("bin/dna-calc"),
        _ => Err(format!("no program updates itself as {product:?}")),
    }
}

type Files = BTreeMap<String, Vec<u8>>;

/// What a finished program says of itself (dna-calc-desktop, updates.rs).
#[derive(Debug, PartialEq, Eq)]
struct Identity {
    version: String,
    build: u64,
    trial: bool,
}

fn identity(program: &[u8]) -> Result<Identity, String> {
    const MARK: &[u8] = b"\ndna-update-identity version=";
    let at = program.windows(MARK.len()).position(|bytes| bytes == MARK).ok_or("the program does not say which build it is")?;
    let line: String = program[at + 1..].iter().take(200).take_while(|byte| **byte != b'\n').map(|byte| char::from(*byte)).collect();
    let part = |name: &str| line.split(' ').find_map(|part| part.strip_prefix(name)?.strip_prefix('=')).ok_or(format!("the program has no {name}"));
    Ok(Identity {
        version: part("version")?.to_owned(),
        build: part("build")?.parse().map_err(|why| format!("the program's build number: {why}"))?,
        trial: part("trial")? == "yes",
    })
}

fn make(options: &Options) -> Result<(), String> {
    let program = program_of(&options.product)?;
    let mut new = read_folder(options.new.as_deref().ok_or("it needs --new")?)?;
    if options.product == BEFORE {
        new.retain(|name, _| !name.contains('/'));
    }
    let exe = new.get(program).ok_or_else(|| format!("the new folder has no {program}"))?;
    let of = identity(exe)?;
    if of.build == 0 {
        return Err("the program was not packaged for updates: it has no build number".into());
    }
    if of.trial != options.trial {
        return Err(if of.trial { "this is a trial's program, with a key of its own: it is not for people" } else { "--trial is for a trial's program" }.into());
    }
    let mut old = Vec::new();
    for folder in &options.old {
        let files = read_folder(folder)?;
        let was = files.get(program).map(|exe| identity(exe)).ok_or_else(|| format!("{} has no {program}", folder.display()))??;
        if was.build >= of.build {
            return Err(format!("{} is build {}, no earlier than this one, {}", folder.display(), was.build, of.build));
        }
        old.push((was, files));
    }
    fs::create_dir_all(&options.out).map_err(|why| why.to_string())?;
    let sent = |file: String, bytes: &[u8]| -> Result<Value, String> {
        fs::write(options.out.join(&file), bytes).map_err(|why| format!("{file}: {why}"))?;
        Ok(json!({ "file": file, "size": bytes.len(), "sha256": calc_verdict::sha256_hex(bytes) }))
    };
    let mut listed = Vec::new();
    for (name, bytes) in &new {
        // The site keeps a file for good under its name, so the name says what is in it.
        let sum = calc_verdict::sha256_hex(bytes);
        let plain = name.replace('/', "-");
        let whole = sent(format!("{plain}.{}.br", &sum[..16]), &patch::pack(bytes).map_err(|why| why.to_string())?)?;
        let mut patches: Vec<Value> = Vec::new();
        for (was, files) in &old {
            let Some(before) = files.get(name).filter(|before| *before != bytes) else { continue };
            let from = calc_verdict::sha256_hex(before);
            if patches.iter().any(|patch| patch["from"] == json!(from)) {
                continue;
            }
            let made = patch::make(before, bytes).map_err(|why| format!("{name}: {why}"))?;
            // Read back as an installed program will, before anybody signs it.
            let mut back = Vec::with_capacity(bytes.len());
            patch::apply(&mut std::io::Cursor::new(before), &made, bytes.len() as u64, &mut back).map_err(|why| format!("{name}: {why}"))?;
            if back != *bytes {
                return Err(format!("the patch of {name} from build {} makes another file", was.build));
            }
            println!("UPDATE {name}: {} bytes from build {}, {} whole", made.len(), was.build, whole["size"]);
            if (made.len() as u64) < whole["size"].as_u64().unwrap_or(0) {
                let mut patch = sent(format!("{plain}.{}-{}.patch", &from[..16], &sum[..16]), &made)?;
                patch["from"] = json!(from);
                patches.push(patch);
            }
        }
        listed.push(json!({ "name": name, "size": bytes.len(), "sha256": sum, "whole": whole, "patches": patches }));
    }
    // An older DNA Calc takes a short list only, and has to get a whole program of it: of a long one the files beside the
    // program. A folder below it, such as the IDE's, never comes in part.
    let mut more = Vec::new();
    if listed.len() > release::FIRST_FILES {
        let beside = |file: &Value| file["name"].as_str().map(Path::new).and_then(Path::parent) == Path::new(program).parent();
        (listed, more) = listed.into_iter().partition(beside);
        if listed.len() > release::FIRST_FILES {
            return Err("the program's own folder has more files than an older DNA Calc takes".into());
        }
    }
    let mut list = json!({
        "format": release::FORMAT, "product": options.product, "version": of.version, "build": of.build,
        "notes": options.notes, "files": listed,
    });
    if !more.is_empty() {
        list["more"] = json!(more);
    }
    let list = serde_json::to_vec_pretty(&list).map_err(|why| why.to_string())?;
    fs::write(options.out.join("release.json"), list).map_err(|why| why.to_string())?;
    let _ = fs::remove_file(options.out.join("release.json.minisig"));
    println!("UPDATE {} {} build {}: {}", options.product, of.version, of.build, options.out.display());
    println!("The owner signs it, and only then it can be published: minisign -S -s dnacalc-update.key -m {}", options.out.join("release.json").display());
    Ok(())
}

/// Updates a copy of each earlier release from `--out`, as the program does, and compares every file with the list.
fn try_all(options: &Options) -> Result<(), String> {
    let program = program_of(&options.product)?;
    let keys = match &options.key {
        Some(key) => vec![key.clone()],
        None => {
            calc_identity::THIS.updates.map(|updates| updates.keys()).unwrap_or_default()
        }
    };
    if keys.is_empty() || options.old.is_empty() {
        return Err("it needs a public key in this build's identity (crates/calc-identity), and --old".into());
    }
    for folder in &options.old {
        let trial = std::env::temp_dir().join(format!("dna-update-check-{}", std::process::id()));
        let _ = fs::remove_dir_all(&trial);
        let done = try_one(options, program, &keys, folder, &trial);
        let _ = fs::remove_dir_all(&trial);
        println!("UPDATE-CHECK {}: {}", folder.display(), done?);
    }
    Ok(())
}

fn try_one(options: &Options, program: &str, keys: &[String], folder: &Path, trial: &Path) -> Result<String, String> {
    let files = read_folder(folder)?;
    let was = identity(files.get(program).ok_or_else(|| format!("{} has no {program}", folder.display()))?)?;
    let install = trial.join("install");
    for (name, bytes) in &files {
        let path = install.join(name);
        fs::create_dir_all(path.parent().unwrap_or(&install)).and_then(|()| fs::write(&path, bytes)).map_err(|why| format!("{name}: {why}"))?;
    }
    let of = Program { product: options.product.clone(), formerly: None, helpers: vec![calc_identity::places::CALCVBA.into()], build: was.build, keys: keys.to_vec(), site: String::new() };
    let place = Place::new(of, &install.join(program), &trial.join("updates")).map_err(|why| why.to_string())?;
    let fetched = std::cell::Cell::new(0);
    let found = place.check(&|name, most| {
        let bytes = fs::read(options.out.join(name)).map_err(|why| format!("{name}: {why}"))?;
        fetched.set(fetched.get() + bytes.len());
        if bytes.len() as u64 <= most { Ok(Some(bytes)) } else { Err(format!("{name} is larger than the list says")) }
    })?;
    let Found::Ready(release) = found else { return Err(format!("build {} finds no update", was.build)) };
    drop(place.enter(Kind::Window, &[]).map_err(|why| why.to_string())?);
    match finish::finish(&place, finish::How::Closed, &finish::Patience::default()) {
        finish::Outcome::Updated => {}
        other => return Err(format!("{other:?}")),
    }
    for file in &release.files {
        if calc_update::sha256_of(&install.join(&file.name)).ok().as_ref() != Some(&file.sha256) {
            return Err(format!("{} is not the file of the release", file.name));
        }
    }
    Ok(format!("build {} becomes {} build {} with {} bytes fetched", was.build, release.version, release.build, fetched.get()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: a made-up program in folders.
    #[test]
    fn a_release_is_made_only_of_a_later_build_for_people() {
        let folder = std::env::temp_dir().join(format!("dna-update-package-{}", std::process::id()));
        // Text that hardly packs, since a patch is listed only where it is smaller than the whole file.
        let body: String = (0..500).map(|line| calc_verdict::sha256_hex(format!("{line}").as_bytes())).collect();
        let write = |name: &str, build: u64, trial: &str| {
            fs::create_dir_all(folder.join(name)).unwrap();
            let program = format!("program\ndna-update-identity version=0.3.{build} build={build} trial={trial}\n{body}");
            fs::write(folder.join(name).join(CALC_EXE), program).unwrap();
            fs::write(folder.join(name).join("LICENSE"), "MIT").unwrap();
            folder.join(name)
        };
        let (old, new, everyday, trial) = (write("old", 7, "no"), write("new", 9, "no"), write("everyday", 0, "no"), write("trial", 9, "yes"));
        let options = |new: &Path, old: &Path| Options {
            product: "dnacalc-windows-x64".into(), new: Some(new.to_owned()), out: folder.join("out"), old: vec![old.to_owned()],
            notes: vec!["Faster".into()], key: None, trial: false,
        };
        assert!(make(&options(&old, &new)).unwrap_err().contains("no earlier"));
        assert!(make(&options(&everyday, &old)).unwrap_err().contains("no build number"));
        assert!(make(&options(&trial, &old)).unwrap_err().contains("not for people"));
        make(&options(&new, &old)).unwrap();
        let list: Value = serde_json::from_slice(&fs::read(folder.join("out/release.json")).unwrap()).unwrap();
        assert_eq!((list["build"].as_u64(), list["version"].as_str(), list["files"].as_array().unwrap().len()), (Some(9), Some("0.3.9"), 2));
        assert_eq!(list["files"][1]["patches"].as_array().unwrap().len(), 1);
        assert!(list["files"][0]["patches"].as_array().unwrap().is_empty(), "the licence did not change");

        // The IDE's many files: a DNA Calc of before takes the program without any of them.
        for file in 0..150 {
            fs::create_dir_all(new.join("IDE")).unwrap();
            fs::write(new.join(format!("IDE/{file}.dll")), format!("{file}")).unwrap();
        }
        make(&options(&new, &old)).unwrap();
        let list: Value = serde_json::from_slice(&fs::read(folder.join("out/release.json")).unwrap()).unwrap();
        let (first, more) = (list["files"].as_array().unwrap(), list["more"].as_array().unwrap());
        assert_eq!((first.len(), more.len()), (2, 150));
        assert_eq!((first[0]["name"].as_str(), first[1]["name"].as_str()), (Some("LICENSE"), Some(CALC_EXE)));
        // The place of before gets none of them.
        make(&Options { product: BEFORE.into(), ..options(&new, &old) }).unwrap();
        let list: Value = serde_json::from_slice(&fs::read(folder.join("out/release.json")).unwrap()).unwrap();
        assert_eq!((list["product"].as_str(), list["files"].as_array().unwrap().len(), list.get("more")), (Some(BEFORE), 2, None));
        fs::remove_dir_all(&folder).unwrap();
    }
}
