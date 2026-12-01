//! dc-58e8s: XLC_MESSAGE text goes to the composition root's status sink (the runtime's
//! AppCommand::SetStatusBar there); the host keeps no copy of its own.
#![cfg(unix)]

use calc_xll_host::{StatusSink, XllHost};
use std::{cell::RefCell, path::PathBuf, process::Command, rc::Rc};

#[derive(Default)]
struct Sink(RefCell<Vec<Option<String>>>);
impl StatusSink for Sink {
    fn set_status_bar(&self, text: Option<String>) {
        self.0.borrow_mut().push(text);
    }
}

// Native-only: runs the system C compiler and dlopens the result.
#[test]
fn message_reaches_the_status_sink_and_false_clears_it() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let include = manifest.join("../calc-xll-abi/include");
    let dir = std::env::temp_dir().join(format!("status-sink-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let library = dir.join("status_addin.so");
    let build = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args(["-std=gnu11", "-Wall", "-Wextra", "-shared", "-fPIC", "-fshort-wchar", "-I"])
        .arg(&include)
        .arg(manifest.join("tests/fixtures/status_addin.c"))
        .arg(include.join("xlcall.c"))
        .arg("-ldl")
        .arg("-o")
        .arg(&library)
        .output()
        .expect("a C compiler (cc) is required");
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let host = XllHost::new(0);
    let sink = Rc::new(Sink::default());
    host.set_status_sink(sink.clone()).unwrap();
    host.load(&library).unwrap();
    assert_eq!(*sink.0.borrow(), [Some("status from add-in".to_string())]);
    host.unload(&library).unwrap();
    assert_eq!(*sink.0.borrow(), [Some("status from add-in".to_string()), None]);
}
