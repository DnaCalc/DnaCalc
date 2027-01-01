//! `cargo xtask libraries`: builds the three C libraries, makes the packages of every language from them, installs those
//! packages as a user would, and runs every sample and every example of the guide (docs/guide/libraries) from them.
//!
//! It publishes nothing. The packages stand in target/libraries/packages. A tool this machine lacks is named in the
//! result as `not run`, never passed over. `--quick` is the part `cargo xtask check` runs after a change of these
//! libraries: this machine's own unoptimised build, without WebAssembly and Windows.
//!
//! `--installed <folder> --source <folder>` builds nothing: it installs the published packages that lie in the first folder,
//! on Linux, Windows or a Mac, and runs the samples of the second, a checkout of the release's own commit.
use crate::cargo::{self, WASM_TARGET, Workspace};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

pub const USAGE: &str = "usage: cargo xtask libraries [--quick | --installed <packages> --source <checkout of their commit> [--out <dir>]]";

/// The crates of the three libraries.
pub const CRATES: [&str; 3] = ["calc-ffi-functions", "calc-ffi-formulas", "calc-hosting-ffi"];
const LIBRARIES: [&str; 3] = ["dnacalc_functions", "dnacalc_formulas", "dnacalc"];
const HOME: &str = "crates/calc-hosting-ffi";
const GUIDE: &str = "docs/guide/libraries";
/// The website's page about the libraries, whose examples are run too.
const SITE_PAGE: &str = "../../site/developers/libraries.md";
const LINUX: &str = "x86_64-unknown-linux-gnu";
/// The oldest C library of Linux the packages run with (Debian 10, Ubuntu 20.04, RHEL 8). `cargo zigbuild` links for it;
/// without that program they need the build machine's own, or a newer one.
const GLIBC: &str = "2.28";
/// The Windows targets, the linker each needs, the folder of a NuGet package and the tag of a wheel.
const WINDOWS: [(&str, &str, &str, &str); 2] = [
    ("x86_64-pc-windows-gnu", "x86_64-w64-mingw32-gcc", "win-x64", "win_amd64"),
    ("i686-pc-windows-gnu", "i686-w64-mingw32-gcc", "win-x86", "win32"),
];
/// Printed between the examples of a page, which run as one program.
const NEXT: &str = "~~ next example ~~";

/// Fails and names every import of the given .wasm files that library.js does not give.
const ONLY_OUR_IMPORTS: &str = r#"
const given = ["dna_clock", "dna_fault", "dna_run"];
const others = process.argv.slice(1).flatMap(file =>
    WebAssembly.Module.imports(new WebAssembly.Module(require("fs").readFileSync(file)))
        .filter(one => one.module !== "dnacalc" || !given.includes(one.name))
        .map(one => `${file} imports ${one.module}.${one.name}, which library.js does not give`));
if (others.length) { console.error(others.join("\n")); process.exit(1); }
"#;

const PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };
/// Windows finds a program by its bare name only when it ends in .exe.
const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };

/// What was tried and how it went.
#[derive(Default)]
pub struct Outcome {
    pub passed: Vec<String>,
    pub failed: Vec<String>,
    pub not_run: Vec<String>,
}

impl Outcome {
    /// One line, for the record of the nightly build.
    pub fn line(&self) -> String {
        let mut line = if self.failed.is_empty() {
            format!("passed: {} samples and guide pages", self.passed.len())
        } else {
            format!("failed: {}", self.failed.join(", "))
        };
        if !self.not_run.is_empty() {
            line += &format!("; not run: {}", self.not_run.join(", "));
        }
        line
    }

    /// Leaves the outcome for `cargo xtask systems compare`.
    fn keep(&self, dir: &Path) -> Result<(), String> {
        let states = [(&self.passed, "ok"), (&self.failed, "FAILED"), (&self.not_run, "ignored")];
        let table: String = states
            .iter()
            .flat_map(|(names, state)| names.iter().map(move |name| format!("published library\t{name}\t{state}\n")))
            .collect();
        write(&dir.join("tests.tsv"), table)?;
        write(&dir.join("system.json"), serde_json::json!({"system": crate::systems::system(), "broken": []}).to_string())
    }

    fn note(&mut self, name: &str, result: Result<(), String>) {
        match result {
            Ok(()) => {
                println!("LIBRARIES ok      {name}");
                self.passed.push(name.to_owned());
            }
            Err(why) => {
                println!("LIBRARIES FAILED  {name}\n{why}");
                self.failed.push(name.to_owned());
            }
        }
    }

    fn missing(&mut self, what: &str) {
        println!("LIBRARIES not run: {what}");
        self.not_run.push(what.to_owned());
    }
}

/// Whether the libraries have no dependency in WebAssembly that wants its imports from wasm-bindgen: library.js doesn't
/// give them. Takes a second; building the libraries ([`ONLY_OUR_IMPORTS`]) finds whatever else a dependency may want.
pub fn stays_plain(root: &Path) -> Result<(), String> {
    let mut tree = Command::new(cargo::cargo_program());
    tree.current_dir(root).args(["tree", "--locked", "--target", WASM_TARGET, "--edges", "normal"]);
    for library in CRATES {
        tree.args(["-p", library]);
    }
    let found = run(tree.args(["--invert", "wasm-bindgen"]))?;
    if found.trim().is_empty() {
        return Ok(());
    }
    Err(format!("the JavaScript library would not load, because a dependency brings wasm-bindgen:\n{found}"))
}

/// The program's standard output, or everything it said.
fn run(command: &mut Command) -> Result<String, String> {
    let out = cargo::output(command)?;
    let said = cargo::text(&out.stdout).replace("\r\n", "\n");
    if out.status.success() {
        return Ok(said);
    }
    let errors = cargo::text(&out.stderr);
    Err(format!("{:?} ended with {:?}\n{said}{errors}", cargo::argv(command), out.status.code()))
}

fn has(program: &str, arguments: &[&str]) -> bool {
    Command::new(program).args(arguments).output().is_ok_and(|out| out.status.success())
}

fn write(path: &Path, text: impl AsRef<[u8]>) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map(|text| text.replace("\r\n", "\n")).map_err(|e| format!("{}: {e}", path.display()))
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    fs::copy(from, to).map(|_| ()).map_err(|e| format!("{}: {e}", from.display()))
}

/// The files of a folder that git keeps or would keep, relative to it.
fn files(root: &Path, folder: &str) -> Result<Vec<String>, String> {
    let list = cargo::git(root, &["ls-files", "--cached", "--others", "--exclude-standard", "-z", folder])?;
    let mut found: Vec<String> = list
        .split('\0')
        .filter_map(|path| path.strip_prefix(folder)?.strip_prefix('/').map(str::to_owned))
        .filter(|path| root.join(folder).join(path).is_file())
        .collect();
    found.sort();
    Ok(found)
}

struct Build<'a> {
    ws: &'a Workspace,
    version: String,
    quick: bool,
    /// The packages are the published ones: they are tried, not made.
    published: bool,
    /// target/libraries: `packages`, `stage` with their files, `try` where they are installed and run.
    out: PathBuf,
    outcome: Outcome,
}

/// What one target built.
struct Native {
    folder: PathBuf,
    /// The folder of a NuGet package: linux-x64.
    platform: &'static str,
    wheel: String,
}

impl Native {
    /// The library's file, and its name in the packages for .NET and PowerShell. Windows does not tell `dnacalc.dll` from the assembly
    /// `DnaCalc.dll`, so there it has a name of its own.
    fn for_dotnet(&self) -> (&'static str, &'static str) {
        if self.platform == "linux-x64" { ("libdnacalc.so", "libdnacalc_native.so") } else { ("dnacalc.dll", "dnacalc_native.dll") }
    }
}

impl Build<'_> {
    fn stage(&self) -> PathBuf {
        self.out.join("stage")
    }
    fn packages(&self) -> PathBuf {
        self.out.join("packages")
    }
    fn trial(&self, name: &str) -> Result<PathBuf, String> {
        let folder = self.out.join("try").join(name);
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        Ok(folder)
    }
    fn home(&self) -> PathBuf {
        self.ws.root.join(HOME)
    }

    fn cargo(&self, verb: &str, profile: Option<&str>, target: Option<&str>, crates: &[&str]) -> Result<(), String> {
        let mut command = Command::new(cargo::cargo_program());
        command.current_dir(&self.ws.root).args([verb, "--locked"]);
        if let Some(profile) = profile {
            // A folder of its own, because these builds leave the names of the functions out.
            command.args(["--profile", profile, "--target-dir", "target/libraries/build"]);
            command.env("CARGO_PROFILE_RELEASE_STRIP", "symbols").env("CARGO_INCREMENTAL", "0");
            let flags = std::env::var("RUSTFLAGS").unwrap_or_default();
            command.env("RUSTFLAGS", cargo::without_builders_folders(&self.ws.root, &flags)?);
        }
        if let Some(target) = target {
            command.args(["--target", target]);
        }
        for name in crates {
            command.args(["-p", name]);
        }
        if verb == "rustc" {
            // Rust puts all functions of a Windows object file in one section, so the linker cannot leave out the
            // unused ones: dnacalc_formulas.dll had 59 MB instead of 9. Link-time optimisation leaves them out, and
            // works only where nothing but the DLL is made.
            command.args(["--lib", "--crate-type", "cdylib"]).env("CARGO_PROFILE_RELEASE_LTO", "thin");
        }
        let started = Instant::now();
        println!("LIBRARIES building {:?}", cargo::argv(&command));
        run(&mut command)?;
        println!("LIBRARIES built in {} s", started.elapsed().as_secs());
        Ok(())
    }

    /// This machine's libraries, as Linux on x86-64 has them.
    fn linux(&mut self) -> Result<Native, String> {
        if self.quick {
            self.cargo("build", None, None, &CRATES)?;
            let folder = self.stage().join("linux");
            for name in LIBRARIES {
                let (from, to) = (self.ws.target_dir().join(format!("debug/lib{name}.so")), folder.join(format!("lib{name}.so")));
                copy(&from, &to)?;
                run(Command::new("strip").arg(&to))?; // the packages are then made in seconds
            }
            return Ok(Native { folder, platform: "linux-x64", wheel: "linux_x86_64".into() });
        }
        let zig = has("cargo-zigbuild", &["--version"]);
        if zig {
            self.cargo("zigbuild", Some("release"), Some(&format!("{LINUX}.{GLIBC}")), &CRATES)?;
        } else {
            self.outcome.missing("the build for older Linux systems (no cargo-zigbuild)");
            self.cargo("build", Some("release"), Some(LINUX), &CRATES)?;
        }
        let folder = self.out.join("build").join(LINUX).join("release");
        let needs = glibc(&run(Command::new("objdump").arg("-T").arg(folder.join("libdnacalc.so")))?)
            .ok_or("libdnacalc.so names no version of glibc")?;
        if zig && format!("{}.{}", needs.0, needs.1) != GLIBC && needs > (2, 28) {
            return Err(format!("libdnacalc.so needs glibc {}.{}, not {GLIBC}", needs.0, needs.1));
        }
        let least = if zig { (2, 28) } else { needs };
        Ok(Native { folder, platform: "linux-x64", wheel: format!("manylinux_{}_{}_x86_64", least.0, least.1) })
    }

    fn windows(&mut self) -> Result<Vec<Native>, String> {
        let targets = run(Command::new("rustup").args(["target", "list", "--installed"])).unwrap_or_default();
        let mut made = Vec::new();
        for (target, linker, platform, wheel) in WINDOWS {
            if !targets.lines().any(|line| line == target) || !has(linker, &["--version"]) {
                self.outcome.missing(&format!("the {platform} libraries (no {target} target or no {linker})"));
                continue;
            }
            for name in CRATES {
                self.cargo("rustc", Some("release"), Some(target), &[name])?;
            }
            for library in LIBRARIES {
                let file = self.out.join("build").join(target).join("release").join(format!("{library}.dll"));
                let objdump = linker.replace("-gcc", "-objdump");
                if let Some(name) = decorated(&run(Command::new(objdump).arg("-p").arg(&file))?) {
                    return Err(format!("{platform}: {library}.dll asks Windows for {name}, which it does not have, so it would not load"));
                }
            }
            made.push(Native { folder: self.out.join("build").join(target).join("release"), platform, wheel: wheel.into() });
        }
        Ok(made)
    }

    /// The licences of every crate in the libraries, with their texts.
    fn notices(&self) -> Result<PathBuf, String> {
        let mut command = Command::new(cargo::cargo_program());
        command.current_dir(&self.ws.root).args(["metadata", "--locked", "--format-version", "1"]);
        let metadata: Value = serde_json::from_str(&run(&mut command)?).map_err(|e| e.to_string())?;
        let mut tree = Command::new(cargo::cargo_program());
        tree.current_dir(&self.ws.root)
            .args(["tree", "--locked", "-p", CRATES[2], "--edges", "normal", "--target", "all", "--prefix", "none", "--format", "{p}"]);
        let linked = run(&mut tree)?;
        let linked: Vec<(&str, &str)> = linked
            .lines()
            .filter_map(|line| {
                let mut words = line.split(' ');
                Some((words.next()?, words.next()?.strip_prefix('v')?))
            })
            .collect();
        let mut text = read(&self.ws.root.join("deploy/notices/ported.txt"))?;
        let mut rows = BTreeMap::new();
        for package in metadata["packages"].as_array().ok_or("cargo metadata reports no packages")? {
            let field = |name: &str| package[name].as_str().unwrap_or_default();
            if package["source"].is_null() || !linked.contains(&(field("name"), field("version"))) {
                continue;
            }
            let folder = Path::new(field("manifest_path")).parent().ok_or("a crate has no folder")?;
            rows.insert((field("name"), field("version")), (field("license"), licence_files(folder)?));
        }
        for ((name, version), (licence, texts)) in &rows {
            text += &format!("\n{}\n{name} {version}: {licence}\n{0}\n", "=".repeat(78));
            for one in texts {
                text += &format!("\n{}\n", one.trim_end());
            }
            if texts.is_empty() {
                text += "\nThe crate has no file with its licence's text.\n";
            }
        }
        let path = self.stage().join("THIRD-PARTY-NOTICES.txt");
        write(&path, text)?;
        Ok(path)
    }

    /// The headers, the libraries and the C samples: a tarball, and for Windows a zip file.
    fn c_package(&self, native: &Native, notices: &Path) -> Result<(), String> {
        let name = format!("dnacalc-libraries-{}-{}", self.version, native.platform);
        let folder = self.stage().join(&name);
        for one in CRATES {
            for file in files(&self.ws.root, &format!("crates/{one}/include"))? {
                copy(&self.ws.root.join(format!("crates/{one}/include")).join(&file), &folder.join("include").join(&file))?;
            }
        }
        let windows = native.platform != "linux-x64";
        for library in LIBRARIES {
            if windows {
                copy(&native.folder.join(format!("{library}.dll")), &folder.join("bin").join(format!("{library}.dll")))?;
                let import = format!("lib{library}.dll.a");
                copy(&native.folder.join(&import), &folder.join("lib").join(&import))?;
            } else {
                let file = format!("lib{library}.so");
                copy(&native.folder.join(&file), &folder.join("lib").join(&file))?;
                let words = format!(
                    "prefix=${{pcfiledir}}/../..\nName: {library}\nDescription: DNA Calc for C\nURL: https://dnacalc.com\nVersion: {}\n\
                     Cflags: -I${{prefix}}/include\nLibs: -L${{prefix}}/lib -l{library}\n",
                    self.version
                );
                write(&folder.join("lib/pkgconfig").join(format!("{library}.pc")), words)?;
            }
        }
        for file in files(&self.ws.root, &format!("{HOME}/examples"))?.iter().filter(|file| file.ends_with(".c")) {
            copy(&self.home().join("examples").join(file), &folder.join("examples").join(file))?;
        }
        if windows {
            copy(&self.home().join("examples/loan.vbs"), &folder.join("examples/loan.vbs"))?;
        }
        copy(&self.home().join("vba/DnaCalc.bas"), &folder.join("vba/DnaCalc.bas"))?;
        for page in files(&self.ws.root, GUIDE)?.iter().filter(|page| page.ends_with(".md")) {
            copy(&self.ws.root.join(GUIDE).join(page), &folder.join("guide").join(page))?;
        }
        copy(&self.ws.root.join("LICENSE"), &folder.join("LICENSE"))?;
        copy(notices, &folder.join("THIRD-PARTY-NOTICES.txt"))?;
        if windows {
            self.zip(&format!("{name}.zip"), &name)
        } else {
            let made = self.packages().join(format!("{name}.tar.gz"));
            run(Command::new("tar")
                .args(["--sort=name", "--owner=0", "--group=0", "--numeric-owner", "-czf"])
                .arg(made)
                .arg("-C")
                .arg(self.stage())
                .arg(&name))
            .map(|_| ())
        }
    }

    fn zip(&self, file: &str, folder: &str) -> Result<(), String> {
        let made = self.packages().join(file);
        run(Command::new(PYTHON).current_dir(self.stage()).args(["-m", "zipfile", "-c"]).arg(made).arg(folder)).map(|_| ())
    }

    fn wheel(&self, native: &Native, notices: &Path) -> Result<PathBuf, String> {
        let library = if native.platform == "linux-x64" { "libdnacalc.so" } else { "dnacalc.dll" };
        let made = run(Command::new(PYTHON)
            .arg(self.home().join("python/wheel.py"))
            .args([&self.version, &native.wheel])
            .arg(native.folder.join(library))
            .arg(self.packages())
            .arg(self.ws.root.join("LICENSE"))
            .arg(notices))?;
        Ok(PathBuf::from(made.trim()))
    }

    /// The NuGet packages, and the PowerShell module, which is made of what they are made of.
    fn dotnet(&self, natives: &[Native], notices: &Path) -> Result<(), String> {
        let staged = self.stage().join("nuget");
        for native in natives {
            let (from, to) = native.for_dotnet();
            copy(&native.folder.join(from), &staged.join(format!("runtimes/{}/native/{to}", native.platform)))?;
        }
        copy(notices, &staged.join("THIRD-PARTY-NOTICES.txt"))?;
        let artifacts = self.stage().join("dotnet");
        for project in ["DnaCalc", "DnaCalc.Excel"] {
            run(Command::new("dotnet")
                .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
                .arg("pack")
                .arg(self.home().join(format!("dotnet/{project}/{project}.csproj")))
                .args(["-c", "Release", "--nologo", "-v", "quiet", "--artifacts-path"])
                .arg(&artifacts)
                .arg("-o")
                .arg(self.packages())
                .arg(format!("-p:Version={}", self.version))
                .arg(format!("-p:DnaCalcFiles={}", staged.display())))?;
        }

        let module = self.stage().join("DnaCalc");
        for file in files(&self.ws.root, &format!("{HOME}/powershell/DnaCalc"))? {
            copy(&self.home().join("powershell/DnaCalc").join(&file), &module.join(&file))?;
        }
        for file in ["DnaCalc.dll", "DnaCalc.Excel.dll"] {
            copy(&artifacts.join("bin/DnaCalc.Excel/release").join(file), &module.join("lib").join(file))?;
        }
        for native in natives {
            let (from, to) = native.for_dotnet();
            copy(&native.folder.join(from), &module.join(format!("lib/runtimes/{}/native/{to}", native.platform)))?;
        }
        copy(&self.ws.root.join("LICENSE"), &module.join("LICENSE"))?;
        copy(notices, &module.join("THIRD-PARTY-NOTICES.txt"))?;
        copy(&self.ws.root.join(GUIDE).join("powershell.md"), &module.join("README.md"))?;
        self.zip(&format!("DnaCalc-PowerShell-{}.zip", self.version), "DnaCalc")
    }

    fn npm(&self, notices: &Path) -> Result<PathBuf, String> {
        self.cargo("build", Some("web"), Some(WASM_TARGET), &CRATES)?;
        let staged = self.stage().join("npm");
        for file in files(&self.ws.root, &format!("{HOME}/js"))?.iter().filter(|file| !file.starts_with('.')) {
            copy(&self.home().join("js").join(file), &staged.join(file))?;
        }
        for library in LIBRARIES {
            let file = format!("{library}.wasm");
            copy(&self.out.join("build").join(WASM_TARGET).join("web").join(&file), &staged.join(&file))?;
        }
        // A dependency that wants something of a browser would keep the library from loading.
        run(Command::new("node").arg("-e").arg(ONLY_OUR_IMPORTS).arg("--").args(LIBRARIES.map(|library| staged.join(library).with_extension("wasm"))))?;
        copy(&self.ws.root.join("LICENSE"), &staged.join("LICENSE"))?;
        copy(notices, &staged.join("THIRD-PARTY-NOTICES.txt"))?;
        copy(&self.ws.root.join(GUIDE).join("javascript.md"), &staged.join("README.md"))?;
        run(Command::new(NPM).args(["pack", "--silent", "--pack-destination"]).arg(self.packages()).arg(&staged))?;
        Ok(self.packages().join(format!("dnacalc-{}.tgz", self.version)))
    }

    /// Compares a sample's output with the one the repository keeps.
    fn sample(&self, name: &str, said: Result<String, String>) -> Result<(), String> {
        let said = said?;
        let kept = self.home().join("examples/expected").join(format!("{name}.txt"));
        let got = self.out.join("try/said").join(format!("{name}.txt"));
        write(&got, &said)?;
        if read(&kept)? == said {
            return Ok(());
        }
        let differs = run(Command::new("diff").arg("-u").arg(&kept).arg(&got)).err();
        Err(differs.filter(|why| !why.starts_with("cannot start")).unwrap_or_else(|| format!("the output differs:\n{said}")))
    }

    /// Whether there is such a sample: the source of a published version can be older than it.
    fn has(&self, sample: &str) -> bool {
        !self.published || self.home().join(sample).exists()
    }

    /// The outcome of a wrapper's own cases. A published package can be older than they are.
    fn cases(&self, said: Result<String, String>) -> Result<(), String> {
        match said {
            Err(why) if !self.published => Err(why),
            Ok(said) if !self.published && said.trim_end() != "ok" => Err(said),
            _ => Ok(()),
        }
    }

    /// Runs the examples of a page, which are one program, and compares what each prints with what the page says.
    fn page(&self, page: &str, language: &str, between: &str, start: impl FnOnce(&str) -> Result<String, String>) -> Result<(), String> {
        let examples = examples(&read(&self.ws.root.join(GUIDE).join(page))?, language);
        if examples.is_empty() {
            return Err(format!("{page} has no example in {language}"));
        }
        let program = examples.iter().map(|one| one.code.as_str()).collect::<Vec<_>>().join(&format!("\n{between}\n"));
        let said = start(&program)?;
        let parts: Vec<&str> = said.split(&format!("{NEXT}\n")).collect();
        if parts.len() != examples.len() {
            return Err(format!("{} examples printed {} parts:\n{said}", examples.len(), parts.len()));
        }
        let wrong: Vec<String> = examples
            .iter()
            .zip(parts)
            .filter(|(one, part)| one.output.as_deref().unwrap_or_default().trim_end() != part.trim_end())
            .map(|(one, part)| format!("{page}:{} prints\n{part}", one.line))
            .collect();
        if wrong.is_empty() { Ok(()) } else { Err(wrong.join("\n")) }
    }

    fn try_c(&mut self) -> Result<(), String> {
        let folder = self.trial("c")?;
        let name = format!("dnacalc-libraries-{}-linux-x64", self.version);
        run(Command::new("tar").arg("-xzf").arg(self.packages().join(format!("{name}.tar.gz"))).arg("-C").arg(&folder))?;
        let installed = folder.join(&name);
        let build = |source: &Path, library: &str| -> Result<String, String> {
            let program = folder.join(source.file_stem().unwrap_or_default());
            let flags = run(Command::new("pkg-config")
                .env("PKG_CONFIG_PATH", installed.join("lib/pkgconfig"))
                .args(["--cflags", "--libs", library]))?;
            run(Command::new("cc")
                .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"])
                .arg(source)
                .args(flags.split_whitespace())
                .arg("-o")
                .arg(&program))?;
            run(Command::new(&program).current_dir(&folder).env("LD_LIBRARY_PATH", installed.join("lib")))
        };
        for (sample, library) in [("mortgage", LIBRARIES[0]), ("explain", LIBRARIES[1]), ("loan", LIBRARIES[2])] {
            let said = build(&installed.join(format!("examples/{sample}.c")), library);
            let result = self.sample(&format!("{sample}.c"), said);
            self.outcome.note(&format!("C {sample}"), result);
        }
        for library in LIBRARIES {
            let result = build(&self.home().join("tests/unload.c"), LIBRARIES[0]).and_then(|_| {
                run(Command::new(folder.join("unload")).arg(installed.join(format!("lib/lib{library}.so"))))
            });
            self.outcome.note(&format!("C {library} unloaded by a thread that then ends"), result.map(|_| ()));
        }
        // Each example of the pages for C is a program.
        for (page, name) in [("c.md", "C guide"), (SITE_PAGE, "C website page")] {
            for (index, one) in examples(&read(&self.ws.root.join(GUIDE).join(page))?, "c").iter().enumerate() {
                let source = folder.join(format!("guide{index}.c"));
                write(&source, &one.code)?;
                let result = build(&source, LIBRARIES[2]).and_then(|said| {
                    let wanted = one.output.as_deref().unwrap_or_default();
                    if said.trim_end() == wanted.trim_end() { Ok(()) } else { Err(format!("{page}:{} prints\n{said}", one.line)) }
                });
                self.outcome.note(&format!("{name}, line {}", one.line), result);
            }
        }
        Ok(())
    }

    fn try_python(&mut self, wheel: &Path) -> Result<(), String> {
        let folder = self.trial("python")?;
        if self.quick || !has(PYTHON, &["-m", "pip", "--version"]) {
            if !self.quick {
                self.outcome.missing("pip (the wheel was unpacked by hand)");
            }
            run(Command::new(PYTHON).args(["-m", "zipfile", "-e"]).arg(wheel).arg(folder.join("installed")))?;
        } else {
            run(Command::new(PYTHON)
                .args(["-m", "pip", "install", "--quiet", "--no-index", "--no-deps", "--disable-pip-version-check", "--target"])
                .arg(folder.join("installed"))
                .arg(wheel))?;
        }
        let python = |script: &Path| {
            run(Command::new(PYTHON)
                .current_dir(&folder)
                .env_remove("DNACALC_LIBRARY")
                .env("PYTHONPATH", folder.join("installed"))
                .arg(script))
        };
        for sample in ["mortgage", "explain", "loan"] {
            let said = python(&self.home().join(format!("examples/{sample}.py")));
            let result = self.sample(&format!("{sample}.py"), said);
            self.outcome.note(&format!("Python {sample}"), result);
        }
        if self.has("tests/cases.py") {
            let result = self.cases(python(&self.home().join("tests/cases.py")));
            self.outcome.note("Python cases", result);
        }
        for (page, name) in [("python.md", "Python guide"), (SITE_PAGE, "Python website page")] {
            let result = self.page(page, "python", &format!("print({NEXT:?}, flush=True)"), |program| {
                let script = folder.join("guide.py");
                write(&script, program)?;
                python(&script)
            });
            self.outcome.note(name, result);
        }
        Ok(())
    }

    fn try_dotnet(&mut self) -> Result<(), String> {
        let folder = self.trial("dotnet")?;
        // Only our packages, and a folder of its own for them, so that no earlier build of this version is used.
        write(
            &folder.join("nuget.config"),
            format!(
                "<configuration><packageSources><clear /><add key=\"here\" value=\"{}\" /></packageSources></configuration>\n",
                self.packages().display()
            ),
        )?;
        let version = self.version.clone();
        let project = |name: &str, program: &str| -> Result<String, String> {
            let at = folder.join(name);
            write(&at.join("Program.cs"), program)?;
            write(
                &at.join(format!("{name}.csproj")),
                format!(
                    "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net10.0</TargetFramework>\
                     <InvariantGlobalization>true</InvariantGlobalization></PropertyGroup>\n  \
                     <ItemGroup><PackageReference Include=\"DnaCalc.Excel\" Version=\"{version}\" /></ItemGroup>\n</Project>\n"
                ),
            )?;
            let dotnet = |arguments: &[&str]| {
                run(Command::new("dotnet")
                    .current_dir(&at)
                    .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
                    .env("NUGET_PACKAGES", folder.join("installed"))
                    .env_remove("DNACALC_LIBRARY")
                    .args(arguments))
            };
            dotnet(&["build", "-c", "Release", "--nologo", "-v", "quiet", "-o", "out"])?;
            dotnet(&[&format!("out/{name}.dll")])
        };
        for sample in ["Mortgage", "Explain", "Loan", "Both"] {
            let program = read(&self.home().join(format!("dotnet/examples/{sample}/Program.cs")))?;
            let result = self.sample(&format!("{}.cs", sample.to_lowercase()), project(sample, &program));
            self.outcome.note(&format!("C# {sample}"), result);
        }
        if self.has("dotnet/examples/Cases/Program.cs") {
            let program = read(&self.home().join("dotnet/examples/Cases/Program.cs"))?;
            let result = self.cases(project("Cases", &format!("#nullable enable\n{program}")));
            self.outcome.note("C# cases", result);
        }
        // A program published for one system has all its files in one folder.
        if !self.quick {
        let published = run(Command::new("dotnet")
            .current_dir(folder.join("Mortgage"))
            .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
            .env("NUGET_PACKAGES", folder.join("installed"))
            .args(["publish", "-c", "Release", "--nologo", "-v", "quiet", "-r", "win-x64", "--no-self-contained", "-p:UseAppHost=false", "-o", "windows"]))
        .and_then(|_| one_name_each(&fs::read_dir(folder.join("Mortgage/windows")).map_err(|e| e.to_string())?.flatten().map(|file| file.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>()));
        self.outcome.note("C# published for 64-bit Windows", published);
        }
        for (page, name) in [("csharp.md", "C# guide"), (SITE_PAGE, "C# website page")] {
            let result = self.page(page, "csharp", &format!("Console.WriteLine({NEXT:?});"), |program| project("Guide", program));
            self.outcome.note(name, result);
        }
        Ok(())
    }

    fn try_powershell(&mut self) -> Result<(), String> {
        let folder = self.trial("powershell")?;
        let pwsh = |command: &str| {
            run(Command::new("pwsh")
                .current_dir(&folder)
                .env("PSModulePath", folder.join("installed"))
                .env("POWERSHELL_TELEMETRY_OPTOUT", "1")
                .env("NO_COLOR", "1")
                .env_remove("DNACALC_LIBRARY")
                .args(["-NoProfile", "-NonInteractive", "-Command"])
                .arg(format!("$ErrorActionPreference = 'Stop'; {command}")))
        };
        if self.quick || self.published {
            run(Command::new(PYTHON)
                .args(["-m", "zipfile", "-e"])
                .arg(self.packages().join(format!("DnaCalc-PowerShell-{}.zip", self.version)))
                .arg(folder.join("installed")))?;
        } else {
            // Through a gallery in a folder, which checks the module as the PowerShell Gallery does.
            fs::create_dir_all(folder.join("gallery")).map_err(|e| e.to_string())?;
            fs::create_dir_all(folder.join("installed")).map_err(|e| e.to_string())?;
            let result = pwsh(&format!(
                "Import-Module Microsoft.PowerShell.PSResourceGet; $name = 'dnacalc-' + [guid]::NewGuid(); \
                 Register-PSResourceRepository $name -Uri '{gallery}' -Trusted; \
                 try {{ Publish-PSResource -Path '{module}' -Repository $name; Save-PSResource DnaCalc -Repository $name -Path '{installed}' }} \
                 finally {{ Unregister-PSResourceRepository $name }}",
                gallery = folder.join("gallery").display(),
                module = self.stage().join("DnaCalc").display(),
                installed = folder.join("installed").display()
            ));
            let failed = result.is_err();
            self.outcome.note("PowerShell module through a gallery", result.map(|_| ()));
            if failed {
                return Ok(());
            }
        }
        if self.has("examples/places.ps1") {
            let result = self.sample("places.ps1", pwsh(&format!("& '{}'", self.home().join("examples/places.ps1").display())));
            self.outcome.note("PowerShell places of a table", result);
        }
        let script = |path: &Path| pwsh(&format!("& '{}'", path.display()));
        for sample in ["loan", "tables"] {
            if !self.has(&format!("examples/{sample}.ps1")) {
                continue;
            }
            let result = self.sample(&format!("{sample}.ps1"), script(&self.home().join(format!("examples/{sample}.ps1"))));
            self.outcome.note(&format!("PowerShell {sample}"), result);
        }
        for (page, name) in [("powershell.md", "PowerShell guide"), (SITE_PAGE, "PowerShell website page")] {
            let result = self.page(page, "powershell", &format!("'{NEXT}'"), |program| {
                let path = folder.join("guide.ps1");
                write(&path, program)?;
                script(&path)
            });
            self.outcome.note(name, result);
        }
        if self.has("examples/arguments.ps1") {
            let result = self.sample("arguments.ps1", script(&self.home().join("examples/arguments.ps1")));
            self.outcome.note("PowerShell arguments", result);
        }
        Ok(())
    }

    fn try_javascript(&mut self, package: &Path) -> Result<(), String> {
        let folder = self.trial("javascript")?;
        write(&folder.join("package.json"), "{ \"private\": true, \"type\": \"module\" }\n")?;
        run(Command::new(NPM).current_dir(&folder).args(["install", "--silent", "--offline", "--no-audit", "--no-fund"]).arg(package))?;
        let node = |name: &str| run(Command::new("node").current_dir(&folder).arg(name));
        for sample in ["mortgage", "explain", "loan"] {
            let file = format!("{sample}.js");
            copy(&self.home().join("examples").join(&file), &folder.join(&file))?;
            let result = self.sample(&file, node(&file));
            self.outcome.note(&format!("JavaScript {sample}"), result);
        }
        if self.has("tests/cases.js") {
            copy(&self.home().join("tests/cases.js"), &folder.join("cases.js"))?;
            let result = self.cases(node("cases.js"));
            self.outcome.note("JavaScript cases", result);
        }
        for (page, name) in [("javascript.md", "JavaScript guide"), (SITE_PAGE, "JavaScript website page")] {
            let result = self.page(page, "js", &format!("console.log({NEXT:?});"), |program| {
                write(&folder.join("guide.js"), program)?;
                node("guide.js")
            });
            self.outcome.note(name, result);
        }
        Ok(())
    }

    /// Tries the published packages in `packages`. None of them is for a Mac or for ARM yet, except JavaScript's.
    fn installed(&mut self, packages: &Path) -> Result<(), String> {
        let _ = fs::remove_dir_all(&self.out);
        for name in fs::read_dir(packages).map_err(|e| format!("{}: {e}", packages.display()))?.flatten() {
            copy(&name.path(), &self.packages().join(name.file_name()))?;
        }
        let wheel = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("linux", "x86_64") => Some("manylinux_2_28_x86_64"),
            ("windows", "x86_64") => Some("win_amd64"),
            _ => None,
        };
        if let Some(wheel) = wheel {
            let result = if cfg!(windows) { self.try_windows() } else { self.try_c() };
            if let Err(why) = result {
                self.outcome.note("C", Err(why));
            }
            let wheel = self.packages().join(format!("dnacalc-{}-py3-none-{wheel}.whl", self.version));
            if let Err(why) = self.try_python(&wheel) {
                self.outcome.note("Python", Err(why));
            }
            if has("dotnet", &["--version"]) {
                self.try_dotnet()?;
            } else {
                self.outcome.missing("C# (no dotnet)");
            }
            if has("pwsh", &["-NoProfile", "-Command", "if ($PSVersionTable.PSVersion -lt [version]'7.6') { exit 1 }"]) {
                if let Err(why) = self.try_powershell() {
                    self.outcome.note("PowerShell", Err(why));
                }
            } else {
                self.outcome.missing("PowerShell (no pwsh 7.6)");
            }
        } else {
            self.outcome.missing("C, Python, C# and PowerShell (no package for this system)");
        }
        if has(NPM, &["--version"]) {
            self.try_javascript(&self.packages().join(format!("dnacalc-{}.tgz", self.version)))
        } else {
            self.outcome.missing("JavaScript (no npm)");
            Ok(())
        }
    }

    /// The C samples with Microsoft's compiler, and the COM server from C and from a script, each for 64 and for 32 bits.
    fn try_windows(&mut self) -> Result<(), String> {
        let folder = self.trial("c")?;
        let programs = std::env::var("ProgramFiles(x86)").map_err(|e| e.to_string())?;
        let studio = run(Command::new(format!("{programs}\\Microsoft Visual Studio\\Installer\\vswhere.exe"))
            .args(["-latest", "-products", "*", "-property", "installationPath"]))?;
        let scripts = Path::new(studio.trim()).join("VC\\Auxiliary\\Build");
        let windows = PathBuf::from(std::env::var("SystemRoot").map_err(|e| e.to_string())?);
        for (platform, tools, system) in [("win-x64", "vcvars64.bat", "System32"), ("win-x86", "vcvars32.bat", "SysWOW64")] {
            let name = format!("dnacalc-libraries-{}-{platform}", self.version);
            let zip = self.packages().join(format!("{name}.zip"));
            run(Command::new(PYTHON).args(["-m", "zipfile", "-e"]).arg(zip).arg(&folder))?;
            let installed = folder.join(&name);
            let build = |source: &Path, library: Option<&str>| -> Result<PathBuf, String> {
                let program = installed.join("bin").join(source.file_stem().unwrap_or_default()).with_extension("exe");
                let library = library.map_or_else(String::new, |library| format!("\"{}\"", installed.join(format!("lib/lib{library}.dll.a")).display()));
                // A batch file, because cmd reads quotes on its command line by rules of its own.
                let batch = folder.join("compile.bat");
                write(
                    &batch,
                    format!(
                        "@call \"{}\" >nul || exit /b 1\r\n@cl /nologo /W3 /std:c11 \"/I{}\" \"{}\" \"/Fe{}\" /link {library} ole32.lib oleaut32.lib uuid.lib advapi32.lib\r\n",
                        scripts.join(tools).display(),
                        installed.join("include").display(),
                        source.display(),
                        program.display()
                    ),
                )?;
                run(Command::new("cmd").arg("/c").arg(&batch).current_dir(&folder))?;
                Ok(program)
            };
            for (sample, library) in [("mortgage", LIBRARIES[0]), ("explain", LIBRARIES[1]), ("loan", LIBRARIES[2])] {
                let said = build(&installed.join(format!("examples/{sample}.c")), Some(library))
                    .and_then(|program| run(Command::new(program).current_dir(&folder)));
                let result = self.sample(&format!("{sample}.c"), said);
                self.outcome.note(&format!("{platform} C {sample}"), result);
            }
            let server = installed.join("bin").join("dnacalc.dll");
            let result = build(&self.home().join("tests/com_client.c"), None)
                .and_then(|program| run(Command::new(program).arg(&server).current_dir(&folder)));
            self.outcome.note(&format!("{platform} COM from C"), result.map(|_| ()));
            let register = |arguments: &[&str]| run(Command::new(windows.join(system).join("regsvr32.exe")).args(arguments).arg(&server));
            let result = register(&["/s"])
                .and_then(|_| {
                    run(Command::new(windows.join(system).join("cscript.exe")).arg("//nologo").arg(installed.join("examples/loan.vbs")))
                })
                .and_then(|said| {
                    let payment = "Payment over 240 months: 2,330.33";
                    if said.lines().any(|line| line.trim() == payment) { Ok(()) } else { Err(format!("no line {payment:?}:\n{said}")) }
                });
            self.outcome.note(&format!("{platform} COM from VBScript"), result);
            let result = register(&["/s", "/u"]);
            self.outcome.note(&format!("{platform} registration taken back"), result.map(|_| ()));
        }
        Ok(())
    }

    fn all(&mut self) -> Result<(), String> {
        for folder in ["stage", "packages", "try"] {
            let _ = fs::remove_dir_all(self.out.join(folder));
        }
        fs::create_dir_all(self.packages()).map_err(|e| e.to_string())?;
        let mut natives = vec![self.linux()?];
        if !self.quick {
            natives.extend(self.windows()?);
        }
        let notices = self.notices()?;
        for native in &natives {
            self.c_package(native, &notices)?;
        }
        let wheels = natives.iter().map(|native| self.wheel(native, &notices)).collect::<Result<Vec<_>, _>>()?;
        self.try_c()?;
        self.try_python(&wheels[0])?;
        if has("dotnet", &["--version"]) {
            self.dotnet(&natives, &notices)?;
            self.try_dotnet()?;
            if has("pwsh", &["-NoProfile", "-Command", "exit 0"]) {
                self.try_powershell()?;
            } else {
                self.outcome.missing("PowerShell (no pwsh)");
            }
        } else {
            self.outcome.missing("C# and PowerShell (no dotnet)");
        }
        if self.quick {
            self.outcome.missing("JavaScript (the full run has it)");
        } else if has(NPM, &["--version"]) {
            let package = self.npm(&notices)?;
            self.try_javascript(&package)?;
        } else {
            self.outcome.missing("JavaScript (no npm)");
        }
        self.sums()
    }

    fn sums(&self) -> Result<(), String> {
        let mut names: Vec<String> = fs::read_dir(self.packages())
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let sums = run(Command::new("sha256sum").current_dir(self.packages()).args(&names))?;
        write(&self.packages().join("SHA256SUMS"), sums)?;
        for name in names {
            let bytes = fs::metadata(self.packages().join(&name)).map_err(|e| e.to_string())?.len();
            println!("LIBRARIES package {name}, {:.1} MB", bytes as f64 / 1e6);
        }
        Ok(())
    }
}

/// Whether a published program has our two libraries, and no two files with one name in Windows' eyes.
fn one_name_each(files: &[String]) -> Result<(), String> {
    let mut names: Vec<String> = files.iter().map(|file| file.to_lowercase()).collect();
    names.sort();
    if let Some(pair) = names.windows(2).find(|pair| pair[0] == pair[1]) {
        return Err(format!("two files are {} for Windows", pair[0]));
    }
    match ["dnacalc.dll", "dnacalc_native.dll"].iter().find(|file| !names.iter().any(|name| name == *file)) {
        Some(missing) => Err(format!("{missing} is missing")),
        None => Ok(()),
    }
}

/// The first import of a DLL, in the words of `objdump -p`, whose name still has the size of its arguments, as
/// `GetTickCount@0`. The compiler adds that for 32-bit Windows, and Windows' own libraries have the plain names.
fn decorated(headers: &str) -> Option<&str> {
    let imports = headers.split("The Import Tables").nth(1)?.split("The Export Tables").next()?;
    imports.lines().filter_map(|line| line.split_whitespace().last()).find(|name| {
        name.rsplit_once('@').is_some_and(|(plain, size)| !plain.is_empty() && !size.is_empty() && size.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// The newest version of glibc that `objdump -T` names. Weak names count too, because a loader can refuse a version it
/// does not have even for those.
fn glibc(symbols: &str) -> Option<(u32, u32)> {
    symbols
        .lines()
        .filter_map(|line| {
            let version = line.split("GLIBC_").nth(1)?.split(|c: char| c != '.' && !c.is_ascii_digit()).next()?;
            let mut numbers = version.split('.');
            Some((numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?))
        })
        .max()
}

fn licence_files(folder: &Path) -> Result<Vec<String>, String> {
    // A crate of a git workspace has its licence at the root of the repository.
    for folder in folder.ancestors().take(3) {
        let mut names: Vec<PathBuf> = fs::read_dir(folder)
            .map_err(|e| format!("{}: {e}", folder.display()))?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy().to_uppercase();
                path.is_file() && ["LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"].iter().any(|one| name.starts_with(one))
            })
            .collect();
        names.sort();
        if !names.is_empty() {
            return names.iter().map(|path| fs::read(path).map(|bytes| cargo::text(&bytes)).map_err(|e| e.to_string())).collect();
        }
    }
    Ok(Vec::new())
}

/// An example of a page: a block of code in `language`, and the `text` block right after it, which is what it prints.
struct Example {
    line: usize,
    code: String,
    output: Option<String>,
}

fn examples(page: &str, language: &str) -> Vec<Example> {
    let (mut found, mut lines) = (Vec::<Example>::new(), page.lines().enumerate());
    let mut after_code = false;
    while let Some((at, line)) = lines.next() {
        let Some(kind) = line.strip_prefix("```") else {
            after_code &= line.trim().is_empty();
            continue;
        };
        let block: String = lines.by_ref().map(|(_, line)| line).take_while(|line| *line != "```").flat_map(|line| [line, "\n"]).collect();
        if kind == language {
            found.push(Example { line: at + 1, code: block, output: None });
            after_code = true;
        } else {
            if let (true, "text", Some(last)) = (after_code, kind, found.last_mut()) {
                last.output = Some(block);
            }
            after_code = false;
        }
    }
    found
}

pub fn execute(ws: &Workspace, quick: bool) -> Result<Outcome, String> {
    let mut build = start(ws, ws.target_dir().join("libraries"), quick, false)?;
    build.all()?;
    Ok(build.outcome)
}

/// Tries the published packages in `packages` with the samples of `source`.
pub fn installed(packages: &Path, source: &Path) -> Result<Outcome, String> {
    let source = std::path::absolute(source).map_err(|e| e.to_string())?;
    let out = std::path::absolute("target/libraries-installed").map_err(|e| e.to_string())?;
    let ws = Workspace { root: source, members: Vec::new() };
    let mut build = start(&ws, out, false, true)?;
    build.installed(packages)?;
    Ok(build.outcome)
}

fn start(ws: &Workspace, out: PathBuf, quick: bool, published: bool) -> Result<Build<'_>, String> {
    // The libraries have a version of their own, so that they can be repaired without a new version of the programs.
    let package: Value = serde_json::from_str(&read(&ws.root.join(HOME).join("js/package.json"))?).map_err(|e| e.to_string())?;
    let version = package["version"].as_str().ok_or("js/package.json has no version")?.to_owned();
    if !read(&ws.root.join(HOME).join("powershell/DnaCalc/DnaCalc.psd1"))?.contains(&format!("ModuleVersion = '{version}'")) {
        return Err(format!("DnaCalc.psd1 has another version than {version}, which js/package.json has"));
    }
    Ok(Build { ws, version, quick, published, out, outcome: Outcome::default() })
}

pub fn run_command(raw: &[String]) -> ExitCode {
    let result = match raw {
        [flag, packages, source, folder, rest @ ..] if flag == "--installed" && source == "--source" => {
            installed(Path::new(packages), Path::new(folder)).and_then(|outcome| match rest {
                [] => Ok(outcome),
                [out, dir] if out == "--out" => outcome.keep(Path::new(dir)).map(|()| outcome),
                _ => Err(USAGE.into()),
            })
        }
        _ if !cfg!(all(target_os = "linux", target_arch = "x86_64")) => Err("the packages are made on Linux, x86-64".into()),
        _ => {
            let quick = match raw {
                [] => false,
                [one] if one == "--quick" => true,
                _ => {
                    eprintln!("{USAGE}");
                    return ExitCode::from(2);
                }
            };
            std::env::current_dir()
                .map_err(|e| e.to_string())
                .and_then(|at| Workspace::load(&at))
                .and_then(|ws| execute(&ws, quick))
        }
    };
    match result {
        Ok(outcome) => {
            println!("LIBRARIES {}", outcome.line());
            if outcome.failed.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Err(why) => {
            eprintln!("xtask libraries: {why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_example_has_the_output_that_follows_it() {
        let page = "```js\none();\n```\n\n```text\n1\n```\n```js\ntwo();\n```\nIt prints nothing.\n```text\nnot its output\n```\n```sh\nls\n```\n";
        let found = examples(page, "js");
        let seen: Vec<_> = found.iter().map(|one| (one.line, one.code.as_str(), one.output.as_deref())).collect();
        assert_eq!(seen, [(1, "one();\n", Some("1\n")), (8, "two();\n", None)]);
    }

    #[test]
    fn the_javascript_library_needs_no_wasm_bindgen() {
        assert_eq!(stays_plain(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")), Ok(()));
    }

    #[test]
    fn two_files_that_windows_takes_for_one_are_found() {
        let files = |names: &[&str]| one_name_each(&names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>());
        assert!(files(&["DnaCalc.dll", "dnacalc.dll", "dnacalc_native.dll"]).is_err());
        assert!(files(&["DnaCalc.dll"]).is_err());
        assert_eq!(files(&["DnaCalc.dll", "dnacalc_native.dll"]), Ok(()));
    }

    #[test]
    fn an_import_that_windows_does_not_have_is_found() {
        let headers = |name: &str| {
            format!("The Import Tables (interpreted .idata section contents)\n\tDLL Name: user32.dll\n\t1f2c\t  12  {name}\n\nThe Export Tables\n\t[0] own@8\n")
        };
        assert_eq!(decorated(&headers("SetFocus")), None);
        assert_eq!(decorated(&headers("SetFocus@4")), Some("SetFocus@4"));
    }

    #[test]
    fn versions_of_glibc_compare_as_numbers() {
        let symbols = "0000000000000000      DF *UND*\t0000000000000000 (GLIBC_2.9) open\n\
                       0000000000000000      DF *UND*\t0000000000000000 (GLIBC_2.28) fcntl64\n";
        assert_eq!(glibc(symbols), Some((2, 28)));
    }

    #[test]
    fn a_failure_and_a_missing_tool_are_both_said() {
        let mut outcome = Outcome::default();
        outcome.passed.push("C loan".into());
        outcome.not_run.push("PowerShell (no pwsh)".into());
        assert_eq!(outcome.line(), "passed: 1 samples and guide pages; not run: PowerShell (no pwsh)");
        outcome.failed.push("C# guide".into());
        assert_eq!(outcome.line(), "failed: C# guide; not run: PowerShell (no pwsh)");
    }
}
