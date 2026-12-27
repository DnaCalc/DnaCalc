include!("version-resource.rs");

fn main() {
    link_executable_identity("dna-calc-desktop");
    println!("cargo:rerun-if-changed=icon/calc.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    // The page, an add-in and the object model call each other in turn on this thread. An add-in's reload with a macro
    // after it overflowed the 1 MB that Windows gives by default in an unoptimised build.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() && std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo:rustc-link-arg-bin=dna-calc-desktop=/STACK:16777216");
    }
    // `cargo xtask package onecalc` packs DNA Calc's built page and names the block here: the
    // executable then carries its page. Without it (everyday builds) the page comes from `--assets`,
    // `--url` or a `page` folder beside the executable.
    // The packaging numbers its builds, so that an installed program knows a newer one (src/updates.rs).
    println!("cargo:rerun-if-env-changed=DNACALC_BUILD");
    println!("cargo:rerun-if-env-changed=DNACALC_TRIAL_UPDATE_KEY");
    println!("cargo:rerun-if-env-changed=DNACALC_TRIAL_UPDATE_SITE");
    let build = std::env::var("DNACALC_BUILD").unwrap_or_else(|_| "0".into());
    assert!(build.parse::<u64>().is_ok(), "DNACALC_BUILD is a number of commits, not {build}");
    println!("cargo:rustc-env=DNACALC_BUILD_NUMBER={build}");
    let trial = std::env::var_os("DNACALC_TRIAL_UPDATE_KEY").is_some();
    println!("cargo:rustc-env=DNACALC_TRIAL={}", if trial { "yes" } else { "no" });
    println!("cargo:rustc-check-cfg=cfg(embedded_page)");
    println!("cargo:rerun-if-env-changed=DNACALC_CALC_PAGE");
    if let Some(block) = std::env::var_os("DNACALC_CALC_PAGE") {
        let block = std::path::absolute(block).expect("the page block path");
        println!("cargo:rerun-if-changed={}", block.display());
        println!("cargo:rustc-cfg=embedded_page");
        println!("cargo:rustc-env=CALC_PAGE_BLOCK={}", block.display());
        // The packaged executable is a window program: on Windows no console opens beside it.
        if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
            println!("cargo:rustc-link-arg-bin=dna-calc-desktop=/SUBSYSTEM:WINDOWS");
            println!("cargo:rustc-link-arg-bin=dna-calc-desktop=/ENTRY:mainCRTStartup");
        }
    }
}
