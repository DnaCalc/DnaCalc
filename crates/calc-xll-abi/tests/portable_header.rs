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
    SHOW(xlDnaObject); SHOW(xlDnaPane); SHOW(xlDnaRibbon);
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
        ("xlDnaObject", XL_DNA_OBJECT.into()),
        ("xlDnaPane", XL_DNA_PANE.into()),
        ("xlDnaRibbon", XL_DNA_RIBBON.into()),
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

/// dc-abvpr: an optimising compiler must not turn the header's xlcall_wcslen into the C library's wcslen,
/// which reads 4-byte characters here (Clang 22 and 23 did). Native-only: runs the system C compiler; `CC` picks another.
#[test]
fn the_length_of_a_text_is_counted_in_its_own_characters_when_optimised() {
    let dir = std::env::temp_dir().join(format!("xlcall-length-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("length.c");
    std::fs::write(
        &source,
        r#"#include "xlcall.h"
#ifdef __APPLE__
/* Apple's headers forbid the name with 16-bit wchar_t, so the stand-in gets only the symbol. */
size_t stand_in(const wchar_t *chars) __asm__("_wcslen");
#else
#define stand_in wcslen
#endif
size_t stand_in(const wchar_t *chars) { (void)chars; return 99; }
__attribute__((noinline)) size_t count(const XCHAR *chars) { return xlcall_wcslen(chars); }
int main(int argc, char **argv) {
    (void)argv;
    return argc == 1 && count(L"hello") == 5 && count(L"") == 0 && count(L"h\xe9llo\x4e2d") == 6 ? 0 : 1;
}
"#,
    )
    .unwrap();
    for level in ["-O0", "-O2", "-O3"] {
        let program = dir.join(format!("length{level}"));
        let build = Command::new(compiler())
            .args(["-std=c11", level, "-Wall", "-Wextra", "-Werror", "-fshort-wchar", "-I"])
            .arg(include_dir())
            .arg(&source)
            .arg("-o")
            .arg(&program)
            .output()
            .expect("a C compiler (cc) is required for the portable header test");
        assert!(build.status.success(), "{level}: {}", String::from_utf8_lossy(&build.stderr));
        assert!(Command::new(&program).status().unwrap().success(), "{level}");
    }
}

/// Native-only: runs the system C compiler. A source written for `<windows.h>` finds the texts, memory and
/// clock it needs in `include/linux`, and gets the answers the same program printed on Windows with
/// Microsoft's header (`windows_text.txt`). The older structures have the sizes measured there as well.
/// Linux only, as the header is: Apple's own headers forbid the names of the wide text functions under `-fshort-wchar`.
#[cfg(target_os = "linux")]
#[test]
fn a_source_for_windows_h_gets_the_answers_of_windows() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let dir = std::env::temp_dir().join(format!("xlcall-windows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sizes = dir.join("sizes.c");
    std::fs::write(
        &sizes,
        r#"#include <windows.h>
#include <stddef.h>
_Static_assert(sizeof(XLOPER) == 24 && offsetof(XLOPER, xltype) == 16, "XLOPER");
_Static_assert(sizeof(XLREF) == 6 && sizeof(XLMREF) == 8, "XLREF");
_Static_assert(sizeof(FP) == 16 && offsetof(FP, array) == 8, "FP");
_Static_assert(sizeof(FP12) == 16 && offsetof(FP12, array) == 8, "FP12");
"#,
    )
    .unwrap();
    for level in ["-O0", "-O2"] {
        let program = dir.join(format!("windows{level}"));
        let build = Command::new(compiler())
            .args(["-std=gnu17", level, "-Wall", "-Wextra", "-Werror", "-fshort-wchar", "-I"])
            .arg(include_dir().join("linux"))
            .arg("-I")
            .arg(include_dir())
            .arg(fixtures.join("windows_text.c"))
            .arg(&sizes)
            .arg(include_dir().join("xlcall.c"))
            .arg("-o")
            .arg(&program)
            .output()
            .expect("a C compiler (cc) is required for the portable header test");
        assert!(build.status.success(), "{level}: {}", String::from_utf8_lossy(&build.stderr));
        let output = Command::new(&program).output().unwrap();
        let windows = std::fs::read_to_string(fixtures.join("windows_text.txt")).unwrap();
        assert_eq!(String::from_utf8(output.stdout).unwrap(), windows.replace('\r', ""), "{level}");
    }
}
