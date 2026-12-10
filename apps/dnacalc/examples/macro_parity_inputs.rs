//! Build the source-only VBA packages used by tools/excel-session/macro-parity.
use calc_doc::{SourceModule, SourceModuleKind, source_vba_package_for_sheets};
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [source_dir, output_dir] = args.as_slice() else {
        return Err("usage: macro_parity_inputs <source directory> <output directory>".into());
    };
    fs::create_dir_all(output_dir)?;
    for input in fs::read_dir(source_dir)? {
        let path = input?.path();
        if path.extension().is_none_or(|ext| ext != "bas") {
            continue;
        }
        let source = fs::read_to_string(&path)?.replace("\r\n", "\n").replace('\n', "\r\n");
        let package = source_vba_package_for_sheets(
            &["Data", "Results", "Spare"],
            &[SourceModule {
                name: "ParityCases",
                kind: SourceModuleKind::Standard,
                source: &source,
            }],
        )?;
        fs::write(output_dir.join(path.file_name().unwrap()).with_extension("xlsm"), package)?;
    }
    Ok(())
}
