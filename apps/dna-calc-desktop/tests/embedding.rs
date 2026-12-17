#![cfg(windows)]
//! Divergence bank (dc-a1r06), construction milestone: `dna-calc-desktop -Embedding` with no page
//! builds the runtime and answers COM without creating a WebView (HOST_LAYERS 4.9, 8.2
//! acceptance 2; dc-fxdaz).
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Removes the per-user registration this test made (and only that).
struct Registration(bool);
impl Drop for Registration {
    fn drop(&mut self) {
        if self.0 {
            let _ = Command::new(env!("CARGO_BIN_EXE_dna-calc-desktop"))
                .arg("--unregister-com")
                .output();
        }
    }
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        // The server this test started, by its own handle.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The COM client: Windows PowerShell, late bound, over the running server's class object.
const CLIENT: &str = r#"
$ErrorActionPreference = 'Stop'
$app = $null
for ($i = 0; $i -lt 50 -and -not $app; $i++) {
    try { $app = New-Object -ComObject DnaCalc.Application } catch { Start-Sleep -Milliseconds 200 }
}
if (-not $app) { throw 'no DnaCalc.Application' }
$ws = $app.ActiveWorkbook.Worksheets.Item(1)
$ws.Range('A1').Value2 = 2
$ws.Range('A2').Formula = '=A1*21'
$app.Calculate()
'A2=' + $ws.Range('A2').Value2
# Quit asks about a changed workbook unless the alerts are off, as Excel's does (dc-dac89).
$app.DisplayAlerts = $false
$app.Quit()
"#;

/// Native-only: starts the executable, which publishes DnaCalc.Application, and drives it from
/// an out-of-process COM client (needs `--register-com`'s per-user registration to be present, or
/// the server's own class registration, which the client finds while the server runs).
#[test]
#[allow(non_snake_case)]
fn dc_a1r06__divergence_embedding_without_a_page_answers_com_and_creates_no_webview() {
    let exe = env!("CARGO_BIN_EXE_dna-calc-desktop");
    let registered = Command::new(exe)
        .arg("--com-status")
        .output()
        .unwrap()
        .status
        .success();
    let _registration = Registration(!registered);
    if !registered {
        assert!(
            Command::new(exe)
                .arg("--register-com")
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let child = Command::new(exe)
        .arg("-Embedding")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start dna-calc-desktop -Embedding");
    let pid = child.id();
    let mut server = Server(child);
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", CLIENT])
        .output()
        .expect("run the COM client");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("A2=42"),
        "client: {text} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    // No WebView2 process was started by the server.
    let listing = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!(
                "@(Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Where-Object {{ $_.ParentProcessId -eq {pid} }}).Count"
            ),
        ])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&listing.stdout).trim(), "0");
    // Quit ends the server.
    let started = Instant::now();
    while server.0.try_wait().unwrap().is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the server did not exit after Quit"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}
