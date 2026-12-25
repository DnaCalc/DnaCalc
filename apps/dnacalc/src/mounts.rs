//! The files a command's macros reach ([`calc_host_vba::macro_files`]).

use crate::{Cli, Failure, fail};
use calc_host_vba::{files::FileSession, macro_files::{MacroFilePlan, MacroFiles}};
use calc_macro_security::MacroSecurity;
use std::path::Path;

pub(crate) fn plan(cli: &Cli, answers: Option<&calc_host_vba::DialogAnswers>) -> Result<MacroFilePlan, Failure> {
    let picked: Vec<_> = answers.into_iter().flat_map(|answers| {
        let opened = answers.file_open.values().flatten().map(|path| (path.clone(), false));
        opened.chain(answers.file_save.values().flatten().map(|path| (path.clone(), true)))
    }).collect();
    MacroFiles {
        workbook: Some(Path::new(&cli.book)),
        windows_compatibility: cli.windows_compatibility,
        mounts: cli.mounts.as_deref().map(Path::new),
        unguarded: cli.level == MacroSecurity::Unguarded,
        confined: cli.sandbox,
        picked: &picked,
    }.plan().map_err(fail)
}

/// The files of the command's macros, and the workbook's full name as they see it.
pub(crate) fn configure(
    cli: &Cli,
    answers: Option<&calc_host_vba::DialogAnswers>,
) -> Result<(FileSession, String), Failure> {
    let open = |plan: &MacroFilePlan| {
        let name = plan.full_name().expect("a command names a workbook").to_owned();
        Ok((plan.open().map_err(fail)?, name))
    };
    #[cfg(target_os = "linux")]
    if let Some(sandbox) = &cli.sandbox_plan {
        return open(&sandbox.mounts);
    }
    open(&plan(cli, answers)?)
}
