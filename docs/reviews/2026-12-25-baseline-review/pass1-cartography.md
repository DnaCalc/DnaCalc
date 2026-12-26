# Pass 1 — Architecture & Attack Surface Cartography (DNA Calc Ecosystem)

**Scope Reviewed:** 121 Rust crates across 3 repositories (~1.14M LOC):
- `DnaCalc` (HEAD `b05b5053`): 76 crates (~725k LOC; 1,987 `unsafe` occurrences in core/host/platform/apps)
- `CalcVBA` (HEAD `23401755`): 39 crates (~404k LOC; 5,142 non-test `unsafe` occurrences)
- `CalcForms` (HEAD `cd7c5016`): 6 crates (~17.7k LOC Rust `#![forbid(unsafe_code)]` + 27.9k LOC embedded VBA)

**Detailed Domain Cartographies (scratch reports):**
- [1a-core-calc.md](pass1/1a-core-calc.md) — Core Calculation & Document Stack (12 crates, 374k LOC)
- [1b-host-ffi-vba-bridge.md](pass1/1b-host-ffi-vba-bridge.md) — Host, Object Model, FFI, XLL, COM, JS, Surrogate & VBA Bridge (22 crates, 191k LOC)
- [1c-apps-skins-platform.md](pass1/1c-apps-skins-platform.md) — Cross-Platform Desktop, Skins, Rendering, Forms Integration & Apps (32 crates, 215k LOC)
- [1d-calcvba.md](pass1/1d-calcvba.md) — CalcVBA Compiler, VM3, Cranelift JIT, COM, HAL & Services (39 crates, 404k LOC)
- [1e-calcforms-and-deps.md](pass1/1e-calcforms-and-deps.md) — CalcForms, Cross-Repo Pin Drift, Ecosystem Tools & Third-Party Dependencies

---

## 1. Workspace Topology & Trust Boundaries

```mermaid
flowchart TD
    subgraph Core["Core Portable Calculation & Document Stack (DnaCalc)"]
        CV["calc-value / calc-syntax"] --> CC["calc-catalogue"] --> CF["calc-func"]
        CF --> CFML["calc-fml / calc-formula-kernel"]
        CFML --> CFH["calc-formula-host (Level-0)"]
        CV --> CDM["calc-doc-model"]
        CXML["calc-xml"] --> CDOC["calc-doc (XLSX/XLSB/XLS/Crypto)"]
        CDM --> CDOC
        CDM --> CENG["calc-engine (Recalc Graph)"]
        CFML --> CENG
    end

    subgraph HostExt["Workbook Host, Add-ins & FFI Boundaries (DnaCalc)"]
        CENG --> CH["calc-host (Workbook Session)"]
        CDOC --> CH
        CH --> COM["calc-object-model / calc-com-host (Win + SysV)"]
        CH --> CFFI["calc-hosting-ffi / calc-ffi-*"]
        CFML --> ADDIN["calc-addin-host"]
        ADDIN --> XLL["calc-xll-host / abi / shim"]
        ADDIN --> JS["calc-js-host (V8/QuickJS/Boa) / calc-office-js"]
        CH --> CVBA_B["calc-vba / calc-host-vba / calc-macro-security / calc-vba-debug"]
        SURR["calc-surrogate-wire"] --> ADDIN
    end

    subgraph External["Cross-Repo Runtimes"]
        CALCVBA["CalcVBA (39 crates: Syntax->Bind->IR->VM3/JIT/AOT/WASM + COM + HAL)"]
        CALCFORMS["CalcForms (6 crates: Control-blind PAL + Win/Web + CalcVBA Adapter + 28k LOC VBA)"]
        CALCVBA --> CALCFORMS
        CALCVBA --> CVBA_B
        CALCFORMS --> CVBA_B
    end

    subgraph Apps["Cross-Platform Realizations & Skin Firewall (DnaCalc)"]
        CSH["calc-skin-host"] ---|"calc-skin wire"| UI["dna-skin-runtime / dna-kit / dna-grid / dna-shell / dna-view-*"]
        CH --> CSH
        UI --> WEB["dna-calc-preview + Worker / dna-onecalc (WASM)"]
        UI --> DESK["dna-calc-desktop / dna-onecalc-desktop"]
        PLAT["calc-platform-desktop (WebView2 / WebKitGTK / WKWebView / HTTP / Win32)"] --> DESK
        CFP["calc-form-pane (Win32 ActiveX/HWND)"] --> DESK
        CSH --> CLI["dnacalc (CLI + serve) / dna-terminal (TUI)"]
    end
```

### Major Trust Boundaries
1. **Untrusted Workbook & Formula Input:** XLSX/XLSB/XLS/ZIP/XML/OOXML encryption (`calc-doc`), formula text (`calc-fml`), `FILTERXML` / regex (`calc-func`), OVBA streams (`calcvba-ovba`), MS-OFORMS binary streams (`calcforms-calcvba-adapter`).
2. **Untrusted Native & Script Code Execution:** Native XLL DLLs (`calc-xll-host`/`calc-xll-shim`), COM Automation / `IDispatch` (`calc-com-host`, `calcvba-com`), VBA macros & `Declare` FFI (`calc-vba`, `calcvba-jit`, `calcvba-hal`, `calc-macro-security`), JS add-ins & Office.js (`calc-js-host`, `calc-office-js`), WASM extensions (`dna-ext-sdk`), Windows add-in PE/LZMA unpacking on Linux (`calc-addin-host`).
3. **Host-to-WebView / Network / IPC Surface:** WebView2/WebKitGTK/WKWebView `postMessage` & navigation (`calc-platform-desktop`, `dna-calc-desktop`), `dnacalc serve` HTTP+WebSocket & MCP agent endpoints, `WEBSERVICE`/`IMAGE` outbound HTTP & `IMPORTCSV`/`IMPORTTEXT` local file reads, `calc-surrogate-wire` process boundary, `calcvba-service` & DAP debug sockets.
4. **C ABI & Cross-Language Embedding:** `calc-hosting-ffi`, `calc-ffi-functions`, `calc-ffi-formulas`, `calcvba-comhost`, `calcvba-native-template`, `calc-form-pane`.
5. **Cross-Repo Revision Coupling:** `DnaCalc` pins `CalcVBA@94111d37` and `CalcForms@b99f5fac` (1 commit behind both HEADs; `CalcVBA` lacks a committed `Cargo.lock`; `CalcForms` embeds precompiled `CalcVBA` bytecode images at build time).

---

## 2. Top High-Risk Hotspots Flagged in Pass 1

| Area | Key Verified Hotspots |
|---|---|
| **Core Calc & Doc** | `calc-func/src/ported/excel_numeric/x87.rs:399` (`fptan` double-pop risk); `calc-engine/src/recalc.rs:2966-3369` (`std::thread::scope` dropping TLS + nested `Mutex` poison cascades); `calc-func/src/catalogue/text_format.rs:1381` (`FILTERXML` → `sxd-document` without DOCTYPE guards); `calc-doc` encryption `MAX_SPIN = 10M`, unchecked ZIP/verifier slicing, XLSB record amplification. |
| **C FFI / COM / XLL** | `calc-hosting-ffi` missing null checks + ungated `std::fs` in a `portable` crate + `Dll*` exports lacking `catch_unwind`; `calc-ffi-functions` 9 exports bypassing `catch_unwind` + `dna_last_error` aliasing; `calc-com-host` (`sysv.rs` `expect()` inside `extern "C"`, Windows vtable/cross-thread `Release`); `calc-xll-host` (`post_macro12` & RTD `collect` missing `catch_unwind`, `Pending::drop` `.lock().unwrap()`, TLS `FRAME` erasure). |
| **Desktop / WebView / Servers** | `calc-platform-desktop/src/webview.rs:453` (Windows WebView2 lacks `Source()` origin check & `NavigationStarting`/`NewWindowRequested` lockdown); `dnacalc/src/serve.rs:35,238,414` (unbounded 256 MiB-stack thread/conn + unlimited WS frames); `winhttp.rs:146` & `mac/http.rs:75` (pre-limit OOM); `file_import.rs:15` (symlink/TOCTOU/`/proc` read); `dna-grid/src/rows.rs:399` (`set_inner_html`); `dna-terminal/src/window.rs:356` (TUI title escape injection). |
| **CalcVBA** | 5,142 `unsafe` sites; 11 unguarded `extern "C"` JIT helpers (`calcvba-jit/src/helpers.rs`); 0 `catch_unwind` in `calcvba-comhost` (26 `extern "system"`) & `calcvba-native-template` (23 `extern "system"`); `calcvba-engine/src/engine.rs:1305-1316` unconditional `Box::leak` of `CompiledImage`; `corosensei` & JSPI coroutine TLS isolation; `calcvba-automation/src/safe_array.rs:278` (`SAFETY: ASSUMPTION`); `calcvba-com/src/runtime_state.rs:331` (`W1-com-007`); `calcvba-service/src/listen.rs` unbounded `lines()` & Unix socket TOCTOU. |
| **CalcForms & Deps** | `calcforms-pal/src/scene.rs:1179` (unbounded recursive `render_node` cycle DoS); unbounded global `PICTURES`/`FACES` leaks & 53-bit FNV-1a collisions; `calcforms-pal-win/src/text.rs:431` (`assert_eq!` panic on `FontId`); `calcforms-calcvba-adapter/src/surface.rs:45` (`Instant::now()` on wasm32) & `office.rs` VBA codegen injection; 3 JS engines (`v8`, `rquickjs`, `boa_engine`), 5 `windows-sys` versions, 44 `unsafe` COM `ITypeInfo` sites in `tools/com-descriptor`. |

---

## 3. Unified 16-Slice Ordered Pass 2 Audit Queue

### Wave 2A — DnaCalc Core, FFI, Host & Cross-Platform Realizations
1. **`P2-01`** — `calc-func` (x87 `unsafe`, `FILTERXML`, regex VM), `calc-value`, `calc-catalogue`
2. **`P2-02`** — `calc-doc` (ZIP/OPC/crypto/XLS/XLSB/save), `calc-xml`, `calc-doc-model`, `calc-verdict`
3. **`P2-03`** — `calc-fml` (evaluator/parser/closures), `calc-engine` (parallel recalc/locks/state), `calc-formula-kernel`, `calc-formula-host`
4. **`P2-04`** — `calc-ffi-functions`, `calc-ffi-formulas`, `calc-hosting-ffi`, `calc-com-host` (Win + SysV)
5. **`P2-05`** — `calc-xll-host`, `calc-xll-abi`, `calc-xll-values`, `calc-xll-page`, `calc-xll-shim`, `calc-addin-host`, `calc-surrogate-wire`
6. **`P2-06`** — `calc-host`, `calc-object-model`, `calc-macro-security`, `calc-host-vba`, `calc-vba`, `calc-vba-debug`, `calc-js-host`, `calc-office-js`
7. **`P2-07`** — `calc-platform-desktop`, `dna-calc-desktop`, `dnacalc`, `dna-onecalc-desktop`, `calc-form-pane`
8. **`P2-08`** — `calc-skin`, `calc-skin-host`, `dna-grid`, `dna-kit`, `dna-shell`, `dna-skin-runtime`, `dna-formula-ui`, `dna-calc-preview*`, `dna-ext-sdk`, `dna-terminal`, `dna-forms`, `calc-grid-draw`, `calc-page-export`, `calc-chart-render`, `calc-form-drawing`

### Wave 2B — CalcVBA, CalcForms & Cross-Repo / Tooling / Supply Chain
9. **`P2-09`** — `calcvba-automation` & `calcvba-runtime` (carriers, `SafeArray`, refcounting, `events`, callback thunks)
10. **`P2-10`** — `calcvba-jit` (ABI/helpers/coroutines/runtime), `calcvba-rt-abi`, `calcvba-wasm-code`
11. **`P2-11`** — `calcvba-com`, `calcvba-comhost`, `calcvba-native-template`, `calcvba-pe`, `calcvba-aot`, `calcvba-build`
12. **`P2-12`** — `calcvba-hal`, `calcvba-engine`, `calcvba-host`, `calcvba-host-api`, `calcvba-vm3`, `tools/calcvba-excel`
13. **`P2-13`** — `calcvba-jit` (lowering/defer/native_values), `calcvba-syntax`, `calcvba-bind`, `calcvba-ir`, `calcvba-eval`, `calcvba-lib`, `calcvba-ovba`, `calcvba-office`, `calcvba-service`, `calcvba-debug-agent`, `calcvba-dap`
14. **`P2-14`** — `calcforms-pal` (`scene`, `picture`) & `calcforms-calcvba-adapter` (`surface`, `session`, `runtime`)
15. **`P2-15`** — `calcforms-calcvba-adapter` (`designer`, `office`, `sheet`), `calcforms-pal-win`, `calcforms-pal-web`, `calcforms-bootstrap`, `calcforms-headless-runner`
16. **`P2-16`** — Cross-repo pin drift, `tools/com-descriptor`, `platform/calc-oracle-excel`, `tools/touchstone-client`, `tools/xtask-harness`, and third-party dependency / feature-unification risks.
