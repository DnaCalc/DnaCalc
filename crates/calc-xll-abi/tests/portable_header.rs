//! dc-ljnou: the portable xlcall.h agrees with the Rust ABI, and the C add-in fixture compiles
//! unchanged (no #ifdef in the source) against it with a plain C compiler.
#![cfg(unix)]

use calc_xll_abi::*;
use std::{collections::BTreeMap, path::PathBuf, process::Command};

fn include_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include")
}
fn compiler() -> String {
    std::env::var("CC").unwrap_or_else(|_| "cc".into())
}

/// Native-only: runs the system C compiler. A C probe prints the header's layout and numbers.
#[test]
fn header_layout_and_numbers_match_the_rust_abi() {
    let dir = std::env::temp_dir().join(format!("xlcall-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("probe.c");
    std::fs::write(
        &source,
        r#"#include "xlcall.h"
#include <stdio.h>
#define SHOW(x) printf("%s %lld\n", #x, (long long)(x))
int main(void) {
    SHOW(sizeof(XLOPER12)); SHOW(offsetof(XLOPER12, xltype)); SHOW(sizeof(XLREF12));
    SHOW(sizeof(XLMREF12)); SHOW(offsetof(XLMREF12, reftbl)); SHOW(sizeof(XCHAR));
    SHOW(xltypeNum); SHOW(xltypeStr); SHOW(xltypeBool); SHOW(xltypeRef); SHOW(xltypeErr);
    SHOW(xltypeFlow); SHOW(xltypeMulti); SHOW(xltypeMissing); SHOW(xltypeNil); SHOW(xltypeSRef);
    SHOW(xltypeInt); SHOW(xlbitXLFree); SHOW(xlbitDLLFree); SHOW(xltypeBigData);
    SHOW(xlretSuccess); SHOW(xlretAbort); SHOW(xlretInvXlfn); SHOW(xlretInvCount); SHOW(xlretInvXloper);
    SHOW(xlretStackOvfl); SHOW(xlretFailed); SHOW(xlretUncalced); SHOW(xlretNotThreadSafe);
    SHOW(xlretInvAsynchronous); SHOW(xlretInvArrayFunction);
    SHOW(xlFree); SHOW(xlStack); SHOW(xlCoerce); SHOW(xlSet); SHOW(xlSheetId); SHOW(xlSheetNm);
    SHOW(xlAbort); SHOW(xlGetInst); SHOW(xlGetHwnd); SHOW(xlGetName); SHOW(xlGetFmlaInfo);
    SHOW(xlAsyncReturn); SHOW(xlEventRegister); SHOW(xlRunningOnCluster); SHOW(xlGetInstPtr);
    SHOW(xlfRegister); SHOW(xlfCall); SHOW(xlfRegisterId); SHOW(xlfUnregister); SHOW(xlfSetName);
    SHOW(xlfCaller); SHOW(xlfEvaluate); SHOW(xlfReftext); SHOW(xlfGetWorkspace); SHOW(xlfVolatile);
    SHOW(xlfRtd); SHOW(xlcMessage); SHOW(xlerrValue); SHOW(xlerrNA);
    return 0;
}
"#,
    )
    .unwrap();
    let program = dir.join("probe");
    let build = Command::new(compiler())
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-fshort-wchar", "-I"])
        .arg(include_dir())
        .arg(&source)
        .arg("-o")
        .arg(&program)
        .output()
        .expect("a C compiler (cc) is required for the portable header test");
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let output = Command::new(&program).output().unwrap();
    let printed: BTreeMap<String, i64> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            let (name, value) = line.rsplit_once(' ').unwrap();
            (name.to_string(), value.parse().unwrap())
        })
        .collect();
    let expect: Vec<(&str, i64)> = vec![
        ("sizeof(XLOPER12)", std::mem::size_of::<XlOper12>() as i64),
        ("offsetof(XLOPER12, xltype)", std::mem::offset_of!(XlOper12, xltype) as i64),
        ("sizeof(XLREF12)", std::mem::size_of::<XlRef12>() as i64),
        ("sizeof(XLMREF12)", std::mem::size_of::<XlMRef12>() as i64),
        ("offsetof(XLMREF12, reftbl)", std::mem::offset_of!(XlMRef12, rectangles) as i64),
        ("sizeof(XCHAR)", 2),
        ("xltypeNum", XL_NUM.into()),
        ("xltypeStr", XL_STR.into()),
        ("xltypeBool", XL_BOOL.into()),
        ("xltypeRef", XL_REF.into()),
        ("xltypeErr", XL_ERR.into()),
        ("xltypeFlow", XL_FLOW.into()),
        ("xltypeMulti", XL_MULTI.into()),
        ("xltypeMissing", XL_MISSING.into()),
        ("xltypeNil", XL_NIL.into()),
        ("xltypeSRef", XL_SREF.into()),
        ("xltypeInt", XL_INT.into()),
        ("xlbitXLFree", XL_FREE.into()),
        ("xlbitDLLFree", DLL_FREE.into()),
        ("xltypeBigData", XL_BIG_DATA.into()),
        ("xlretSuccess", SUCCESS.into()),
        ("xlretAbort", ABORT.into()),
        ("xlretInvXlfn", INVALID_FUNCTION.into()),
        ("xlretInvCount", INVALID_COUNT.into()),
        ("xlretInvXloper", INVALID_OPER.into()),
        ("xlretStackOvfl", STACK_OVERFLOW.into()),
        ("xlretFailed", FAILED.into()),
        ("xlretUncalced", UNCALCED.into()),
        ("xlretNotThreadSafe", NOT_THREAD_SAFE.into()),
        ("xlretInvAsynchronous", INVALID_ASYNC.into()),
        ("xlretInvArrayFunction", NOT_CLUSTER_SAFE.into()),
        ("xlFree", XL_FREE_FN.into()),
        ("xlStack", XL_STACK.into()),
        ("xlCoerce", XL_COERCE.into()),
        ("xlSet", XL_SET.into()),
        ("xlSheetId", XL_SHEET_ID.into()),
        ("xlSheetNm", XL_SHEET_NM.into()),
        ("xlAbort", XL_ABORT.into()),
        ("xlGetInst", XL_GET_INST.into()),
        ("xlGetHwnd", XL_GET_HWND.into()),
        ("xlGetName", XL_GET_NAME.into()),
        ("xlGetFmlaInfo", XL_GET_FMLA_INFO.into()),
        ("xlAsyncReturn", XL_ASYNC_RETURN.into()),
        ("xlEventRegister", XL_EVENT_REGISTER.into()),
        ("xlRunningOnCluster", XL_RUNNING_ON_CLUSTER.into()),
        ("xlGetInstPtr", XL_GET_INST_PTR.into()),
        ("xlfRegister", XLF_REGISTER.into()),
        ("xlfCall", XLF_CALL.into()),
        ("xlfRegisterId", XLF_REGISTER_ID.into()),
        ("xlfUnregister", XLF_UNREGISTER.into()),
        ("xlfSetName", XLF_SET_NAME.into()),
        ("xlfCaller", XLF_CALLER.into()),
        ("xlfEvaluate", XLF_EVALUATE.into()),
        ("xlfReftext", XLF_REFTEXT.into()),
        ("xlfGetWorkspace", XLF_GET_WORKSPACE.into()),
        ("xlfVolatile", XLF_VOLATILE.into()),
        ("xlfRtd", XLF_RTD.into()),
        ("xlcMessage", XLC_MESSAGE.into()),
        ("xlerrValue", 15),
        ("xlerrNA", 42),
    ];
    assert_eq!(printed.len(), expect.len());
    for (name, rust) in expect {
        assert_eq!(printed.get(name), Some(&rust), "{name}");
    }
}

/// Native-only: runs the system C compiler. The fixture source has no platform conditional and
/// builds as a shared object with every warning an error.
#[test]
fn the_c_addin_fixture_compiles_unchanged_for_this_platform() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../calc-xll-host/tests/fixtures/portable_addin.c");
    let text = std::fs::read_to_string(&fixture).unwrap();
    assert!(!text.contains("#if") && !text.contains("_WIN32"), "the fixture source is platform neutral");
    let dir = std::env::temp_dir().join(format!("xlcall-fixture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let library = dir.join("portable_addin.so");
    let build = Command::new(compiler())
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC", "-fshort-wchar", "-I"])
        .arg(include_dir())
        .arg(&fixture)
        .arg(include_dir().join("xlcall.c"))
        .arg("-o")
        .arg(&library)
        .output()
        .expect("a C compiler (cc) is required for the portable header test");
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    assert!(library.is_file());
}

/// The C API symbol for a documented name: the prefix, then each dot-separated part with its
/// first letter upper case and the rest lower case (`GET.CELL` -> `xlfGetCell`). It gives every
/// one of the 403 SDK command symbols in docs/architecture/C_API_COMMANDS.md from its XLM name.
fn symbol(prefix: &str, name: &str) -> String {
    let mut out = prefix.to_owned();
    for part in name.split('.') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(&chars.as_str().to_lowercase());
        }
    }
    out
}

/// The header's `#define <prefix>Name <number>` and `#define <prefix>Name (<number> | xlCommand)`.
fn defines(header: &str, prefix: &str) -> BTreeMap<String, i64> {
    header
        .lines()
        .filter_map(|line| line.strip_prefix("#define "))
        .filter_map(|rest| rest.split_once(' '))
        .filter(|(name, _)| name.starts_with(prefix) && name[prefix.len()..].starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|(name, value)| {
            let value = value.trim();
            let number = match value.strip_prefix('(').and_then(|v| v.strip_suffix(" | xlCommand)")) {
                Some(ordinal) => ordinal.parse::<i64>().unwrap() | XL_COMMAND as i64,
                None => value.parse::<i64>().unwrap_or_else(|_| panic!("{name} {value}")),
            };
            (name.to_owned(), number)
        })
        .collect()
}

/// Native-only: reads the header and the command inventory from the repository.
/// dc-snz.2: an add-in's source recompiles against the portable header whichever worksheet
/// function or command it calls: every function number of MS-XLSB's Ftab (calc-catalogue) is
/// an `xlf` define, every SDK command of the inventory an `xlc` define, and `xlUDF` is 255.
#[test]
fn every_documented_function_and_command_number_is_defined() {
    let header = std::fs::read_to_string(include_dir().join("xlcall.h")).unwrap();
    let mut functions = BTreeMap::new();
    for number in 0..=u16::MAX {
        if let Some((spelling, _)) = calc_catalogue::binary_function(number)
            && spelling.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '.')
        {
            functions.insert(symbol("xlf", spelling), i64::from(number));
        }
    }
    assert!(functions.len() > 470, "{}", functions.len());
    assert_eq!(defines(&header, "xlf"), functions);

    let inventory = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/architecture/C_API_COMMANDS.md"),
    )
    .unwrap();
    let mut commands = BTreeMap::new();
    for row in inventory.lines().filter(|l| l.starts_with("| ") && l.contains("| `0x")) {
        let cells: Vec<&str> = row.split('|').map(|c| c.trim().trim_matches('`')).collect();
        let (ordinal, symbol_text, xlm) = (cells[1].parse::<i64>().unwrap(), cells[3], cells[4]);
        assert_eq!(symbol("xlc", xlm), symbol_text, "the naming rule gives the SDK symbol");
        commands.insert(symbol_text.to_owned(), ordinal | XL_COMMAND as i64);
    }
    assert_eq!(commands.len(), 403);
    assert_eq!(defines(&header, "xlc"), commands);
    assert!(header.lines().any(|l| l == format!("#define xlUDF {XL_UDF}")));
}
