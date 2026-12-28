//! The page's forms library must be compiled by the WebAssembly JIT itself.
//! Run it with the WASI host shipped by the same CalcVBA revision Cargo built.
use super::*;

const WASI: &str = "wasm32-wasip1";

pub(super) fn write(ws: &Workspace, out: &Path) -> Result<(), String> {
    let started = Instant::now();
    let node = find_on_path("node")
        .ok_or("install Node.js 22 and put node on PATH to build forms.code")?;
    let libdir = cargo::output(Command::new(cargo::rustc_program()).args([
        "--print",
        "target-libdir",
        "--target",
        WASI,
    ]))?;
    if !libdir.status.success() || !Path::new(cargo::text(&libdir.stdout).trim()).is_dir() {
        return Err(
            "to build forms.code install the Rust target with rustup target add wasm32-wasip1"
                .into(),
        );
    }

    // CalcVBA includes the verifier flag (set from debug assertions) in the JIT
    // configuration. A dev writer's file is refused by a web worker and vice versa.
    // Optimisation makes no difference to the file: the page's own profile links for many minutes.
    let mut profile = profile();
    if profile == PROFILE {
        profile = "web-writer".into();
    }
    let target = ws.target_dir();
    let build = cargo::output(
        Command::new(cargo::cargo_program())
            .current_dir(&ws.root)
            .args([
                "rustc",
                "--locked",
                "--profile",
                &profile,
                "-p",
                "calc-host-vba",
                "--example",
                "forms-code",
                "--features",
                "calc-vba/wasi-jit",
                "--target",
                WASI,
                "--target-dir",
            ])
            .arg(&target)
            .args([
                "--",
                "-C",
                "link-arg=--export-table",
                "-C",
                "link-arg=--growable-table",
                "-C",
                "link-arg=-zstack-size=8388608",
            ]),
    )?;
    if !build.status.success() {
        return Err(format!(
            "building the forms.code writer failed:\n{}",
            cargo::tail(&build.stderr, 40)
        ));
    }
    let built = started.elapsed();
    let metadata = cargo::output(
        Command::new(cargo::cargo_program())
            .current_dir(&ws.root)
            .args([
                "metadata",
                "--locked",
                "--format-version",
                "1",
                "--filter-platform",
                WASI,
            ]),
    )?;
    if !metadata.status.success() {
        return Err(cargo::tail(&metadata.stderr, 20));
    }
    let graph: Value = serde_json::from_slice(&metadata.stdout).map_err(|e| e.to_string())?;
    let root = graph["packages"]
        .as_array()
        .and_then(|packages| {
            packages
                .iter()
                .find(|package| package["name"] == "calcvba-host")
        })
        .and_then(|package| package["manifest_path"].as_str())
        .and_then(|path| Path::new(path).ancestors().nth(3))
        .ok_or("cargo metadata did not locate calcvba-host")?;
    let writer = target
        .join(WASI)
        .join(if profile == "dev" { "debug" } else { &profile })
        .join("examples/forms-code.wasm");
    let run = cargo::output(
        Command::new(node)
            .arg(root.join("scripts/run-wasm.mjs"))
            .arg(writer),
    )?;
    if !run.status.success() || run.stdout.is_empty() {
        return Err(format!(
            "writing forms.code in Node failed:\n{}",
            cargo::tail(&run.stderr, 40)
        ));
    }
    fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    fs::write(out.join("forms.code"), run.stdout)
        .map_err(|e| format!("cannot write forms.code: {e}"))?;
    println!(
        "forms.code took {:.2} s including {:.2} s building the writer",
        started.elapsed().as_secs_f64(),
        built.as_secs_f64()
    );
    Ok(())
}
