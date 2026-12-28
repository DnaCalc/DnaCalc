//! Build the atlas's test instrument from the *same* source as the value
//! model. Keep its temporary, instrumented module out of CalcFunc, including
//! when the atlas is built for a different processor.
use std::{env, fs, path::PathBuf};

const MODEL: &str = "../../crates/calc-func/src/ported/excel_numeric/soft87.rs";

fn main() {
    println!("cargo:rerun-if-changed={MODEL}");
    let source = fs::read_to_string(MODEL).unwrap();
    let mut generated = String::new();
    let mut arrays = Vec::new();
    for line in source.lines() {
        if line == "mod tests {" {
            break;
        }
        if let Some((name, _)) = line
            .strip_prefix("const ")
            .and_then(|s| s.split_once(": ["))
            && name.starts_with('F')
            && name != "FYL2X_INTEL_LOG2"
        {
            arrays.push(name);
        }
        // Keep one line per source line for Location::caller().
        let mut line = line.replace("//!", "//").replace("#![allow", "//#![allow");
        if !line.starts_with("const ") && !line.trim_start().starts_with("//") {
            // FPTAN stores one shared constant outside the two arrays.
            // A change to it must reach both evaluations. FYL2X borrows
            // the significand of the linear term from the Intel path.
            line = line
                .replace(
                    "FPTAN_AMD_CONSTANT",
                    "self::coefficients(\"FPTAN_AMD_CONSTANT\", [FPTAN_AMD_CONSTANT])[0]",
                )
                .replace(
                    "LOG2E_NEAR67.m >> 60",
                    "coefficients(\"FYL2X_AMD_LINEAR\", [(1, LOG2E_NEAR67.m >> 60)])[0].1",
                );
            for name in &arrays {
                if line.contains(name) {
                    line = line.replace(name, &format!("coefficients(\"{name}\", {name})"));
                }
            }
        }
        for var in ["s", "t", "z"] {
            line = line.replace(
                &format!("{var}.m >> 64 << 64"),
                &format!("truncate({var}).m"),
            );
        }
        for f in [
            "cut67",
            "near64",
            "away64",
            "big_round_nearest",
            "mul_rn",
            "add_rn",
            "div_rn",
        ] {
            line = line.replace(&format!("fn {f}("), &format!("fn original_{f}("));
        }
        if line.contains("fn add(self, b: Big)") {
            line.push_str(" record_add(self, b);");
        }
        if line.starts_with("fn round_pack(") {
            line.push_str(" record_round(neg, e, m, sticky);");
        }
        if line.starts_with("fn fyl2x_product(") {
            line.push_str(" record_log(log2, bits);");
        }
        generated.push_str(&line);
        generated.push('\n');
    }
    let generated = generated.trim_end().strip_suffix("#[cfg(test)]").unwrap();
    for name in arrays {
        assert!(
            generated.contains(&format!("coefficients(\"{name}\"")),
            "unused array {name}"
        );
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("instrument.rs"), generated).unwrap();
}
