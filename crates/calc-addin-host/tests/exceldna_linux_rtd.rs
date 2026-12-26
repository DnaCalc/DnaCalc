//! dc-5rwgm: an Excel-DNA add-in on Linux pushes live values into cells. `ExcelAsyncUtil.Observe` and `Run` (Excel-DNA's
//! own RTD server) and an add-in's `ExcelRtdServer` reach the host as `xlfRtd` calls; the add-in set's RTD client
//! ([`AddinHost::enable_rtd`]) drives each server through the .xll's `DnaCalcRtd*` exports (calc_xll_host::rtd), and the
//! updates come back as RTD inputs the session admits and recalculates, as dna-calc-desktop's engine harness does.
//!
//! Needs the Excel-DNA Linux build (`migration/exceldna-linux/build.sh`, `EXCELDNA_LINUX_BUILD`) and a .NET runtime, so the
//! tests are `#[ignore]`d in a default run: `cargo test -p calc-addin-host --test exceldna_linux_rtd -- --ignored --test-threads=1`.
//! Each scenario runs in a child process (a .NET add-in loads once per process, as in Excel).
#![cfg(target_os = "linux")]

#[path = "support/live.rs"]
mod live;
use calc_value::{CalcValue, WorksheetErrorCode};
use live::{Live, is_error, is_na};
use std::time::Duration;

/// Each scenario runs in a child process of this test binary: a .NET add-in loads once per process, as in Excel.
fn isolated(scenario: &str) {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "scenario",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("RTD_SCENARIO", scenario)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success() && text.contains("test result: ok. 1 passed"),
        "{scenario} failed:\n{text}"
    );
}

/// The child: runs the scenario `RTD_SCENARIO` names against one load of the add-in.
#[test]
#[ignore = "run by the scenario tests in a child process"]
fn scenario() {
    let Ok(name) = std::env::var("RTD_SCENARIO") else {
        return;
    };
    let mut live = Live::start();
    match name.as_str() {
        "observe" => an_observe_udf_counts_its_ticks_into_the_cell(&mut live),
        "run" => a_run_udf_shows_na_then_its_result(&mut live),
        "server" => an_rtd_server_with_two_topics_updates_and_disconnects(&mut live),
        "typed" => typed_rtd_values_are_plain_numbers(&mut live),
        "errors" => errors_inside_rtd_servers(&mut live),
        other => panic!("no scenario {other}"),
    }
    live.close();
}

/// Native-only: starts a child process that dlopens the Excel-DNA Linux host and starts CoreCLR.
#[test]
#[ignore = "needs the Excel-DNA Linux build: set EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn observe_counts_ticks() {
    isolated("observe");
}
/// Native-only: starts a child process that dlopens the Excel-DNA Linux host and starts CoreCLR.
#[test]
#[ignore = "needs the Excel-DNA Linux build: set EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn run_shows_na_then_result() {
    isolated("run");
}
/// Native-only: starts a child process that dlopens the Excel-DNA Linux host and starts CoreCLR.
#[test]
#[ignore = "needs the Excel-DNA Linux build: set EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn rtd_server_two_topics_and_disconnect() {
    isolated("server");
}
/// Native-only: starts a child process that dlopens the Excel-DNA Linux host and starts CoreCLR.
#[test]
#[ignore = "needs the Excel-DNA Linux build: set EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn rtd_dates_decimals_and_currency() {
    isolated("typed");
}
/// Native-only: starts a child process that dlopens the Excel-DNA Linux host and starts CoreCLR.
#[test]
#[ignore = "needs the Excel-DNA Linux build: set EXCELDNA_LINUX_BUILD (migration/exceldna-linux/README.md)"]
fn errors_inside_servers() {
    isolated("errors");
}

/// ExcelAsyncUtil.Observe over an observable that counts 1..5: the cell shows #N/A until the first tick, then the
/// ticks the host admits (RefreshData at most once per 2,000 ms throttle), and ends on 5. The completed observable
/// no longer calls xlfRtd, so its topic is disconnected.
fn an_observe_udf_counts_its_ticks_into_the_cell(live: &mut Live) {
    live.enter(1, 1, "=DnaTicks(100,5)");
    assert!(
        is_na(&live.value(1, 1)),
        "before the first tick the cell is #N/A: {:?}",
        live.value(1, 1)
    );
    assert_eq!(live.rtd.connected_topics(), 1);
    let seen = live.until("the fifth tick", Duration::from_secs(15), (1, 1), |live| {
        live.number(1, 1) == Some(5.0)
    });
    let ticks: Vec<f64> = seen.iter().filter_map(|v| v.as_number()).collect();
    assert!(
        ticks.windows(2).all(|w| w[0] < w[1]),
        "ticks only count up: {seen:?}"
    );
    assert!(
        ticks.len() >= 2,
        "at least one tick before the last: {seen:?}"
    );
    // A dependent sees the admitted value through the ordinary recalculation.
    live.enter(1, 2, "=A1*10");
    assert_eq!(live.number(1, 2), Some(50.0));
    live.until(
        "the completed topic disconnected",
        Duration::from_secs(10),
        (1, 1),
        |live| live.rtd.connected_topics() == 0,
    );
    assert_eq!(live.number(1, 1), Some(5.0), "the completed value stays");
}

/// ExcelAsyncUtil.Run: #N/A while the pool thread works, then the result; an exception in the function shows as #VALUE!
/// (Excel-DNA's unhandled-exception handler). A new argument is a new call.
fn a_run_udf_shows_na_then_its_result(live: &mut Live) {
    live.enter(5, 1, "21");
    live.enter(5, 2, "=DnaRunDouble(A5)");
    assert!(is_na(&live.value(5, 2)), "{:?}", live.value(5, 2));
    live.until("the Run result", Duration::from_secs(10), (5, 2), |live| {
        live.number(5, 2) == Some(42.0)
    });
    live.enter(5, 3, "=DnaRunThrow(\"no\")");
    live.until("the Run failure", Duration::from_secs(10), (5, 3), |live| {
        is_error(&live.value(5, 3), WorksheetErrorCode::Value)
    });
    live.enter(5, 1, "5");
    live.until(
        "the new Run result",
        Duration::from_secs(10),
        (5, 2),
        |live| live.number(5, 2) == Some(10.0),
    );
    live.until(
        "the Run topics disconnected",
        Duration::from_secs(10),
        (5, 2),
        |live| live.rtd.connected_topics() == 0,
    );
}

/// The add-in's ExcelRtdServer with two topics: ConnectData's values show at once, a pushed value reaches only its own
/// topic's cells, two cells on one topic share one connection, and clearing the formulas disconnects each topic and then
/// terminates the server (the measured order, dc-26wtr.1.2).
fn an_rtd_server_with_two_topics_updates_and_disconnects(live: &mut Live) {
    live.enter(10, 1, "=DnaRtd(\"a\")");
    live.enter(10, 2, "=DnaRtd(\"b\")");
    live.enter(10, 3, "=DnaRtd(\"a\")");
    live.enter(10, 4, "=B10+1");
    let row = |live: &Live| {
        (
            live.number(10, 1),
            live.number(10, 2),
            live.number(10, 3),
            live.number(10, 4),
        )
    };
    assert_eq!(row(live), (Some(0.0), Some(100.0), Some(0.0), Some(101.0)));
    assert_eq!(live.rtd.connected_topics(), 2, "two topics, three cells");
    live.enter(11, 1, "=DnaRtdPush(\"b\",7)");
    live.until("b pushed", Duration::from_secs(10), (10, 2), |live| {
        live.number(10, 2) == Some(7.0)
    });
    assert_eq!(
        row(live),
        (Some(0.0), Some(7.0), Some(0.0), Some(8.0)),
        "a is unchanged"
    );
    live.enter(11, 2, "=DnaRtdPush(\"a\",3)");
    live.until("a pushed", Duration::from_secs(10), (10, 1), |live| {
        live.number(10, 1) == Some(3.0) && live.number(10, 3) == Some(3.0)
    });
    // Clearing one of a's two cells keeps the topic; clearing the other disconnects it.
    live.enter(10, 3, "1");
    live.idle(Duration::from_millis(300));
    assert_eq!(live.rtd.connected_topics(), 2);
    live.enter(10, 1, "1");
    live.until("a disconnected", Duration::from_secs(10), (10, 1), |live| {
        live.rtd.connected_topics() == 1
    });
    live.enter(10, 2, "2");
    live.until("b disconnected", Duration::from_secs(10), (10, 2), |live| {
        live.rtd.connected_topics() == 0
    });
    live.enter(12, 1, "=DnaRtdLog()");
    assert_eq!(
        live.text(12, 1),
        "start;connect:a;connect:b;disconnect:a;disconnect:b;terminate"
    );
}

/// Excel gives a date, a decimal, a currency and an int from a server as plain numbers, at once and when pushed (Excel
/// 16.0.20625, 25 Dec 2026).
fn typed_rtd_values_are_plain_numbers(live: &mut Live) {
    let typed = [
        ("as:date", 45356.75),
        ("as:decimal", 1.5),
        ("as:currency", 1.5),
        ("as:int", 7.0),
    ];
    for (row, (name, number)) in (13..).zip(typed) {
        live.enter(row, 1, &format!("=DnaRtd(\"{name}\")"));
        assert_eq!(live.number(row, 1), Some(number), "{name} at once");
        live.enter(row, 2, &format!("=DnaRtd(\"typed{row}\")"));
        live.enter(row, 3, &format!("=DnaRtdPush(\"typed{row}\",\"{name}\")"));
        live.until(name, Duration::from_secs(10), (row, 2), |live| {
            live.number(row, 2) == Some(number)
        });
        live.enter(row, 1, "1");
        live.enter(row, 2, "1");
    }
    live.until("they disconnect", Duration::from_secs(10), (13, 1), |live| {
        live.rtd.connected_topics() == 0
    });
}

/// Errors inside servers: a ConnectData that throws shows #VALUE! (Excel-DNA's ExcelRtdServer answers ConnectData with
/// it); an observable that fails after its ticks shows #VALUE!. A RefreshData that fails turns every cell of that server
/// to #N/A, as in Excel (rtd1 D, dc-csqo5): another topic of the same server too, until a push gives it a value again.
fn errors_inside_rtd_servers(live: &mut Live) {
    live.enter(20, 1, "=DnaRtd(\"throw\")");
    assert!(
        is_error(&live.value(20, 1), WorksheetErrorCode::Value),
        "{:?}",
        live.value(20, 1)
    );
    live.enter(20, 2, "=DnaTicksThenFail(2,\"stop\")");
    let seen = live.until(
        "the observable failure",
        Duration::from_secs(10),
        (20, 2),
        |live| is_error(&live.value(20, 2), WorksheetErrorCode::Value),
    );
    assert!(
        is_na(&seen.first().cloned()),
        "the cell starts #N/A: {seen:?}"
    );
    // ExcelRtdServer marks a new topic changed when ConnectData's value differs from the topic's first #N/A, so the
    // fault comes with the topic's first RefreshData. D20 reads another topic of the same server.
    live.enter(20, 4, "=DnaRtd(\"a\")");
    live.enter(20, 3, "=DnaRtd(\"refreshfault\")");
    live.until("the failing refresh", Duration::from_secs(10), (20, 3), |live| {
        is_na(&live.value(20, 3)) && is_na(&live.value(20, 4))
    });
    live.enter(21, 1, "=DnaRtdPush(\"a\",3)");
    live.until("a pushed after the failure", Duration::from_secs(10), (20, 4), |live| {
        live.number(20, 4) == Some(3.0)
    });
}
