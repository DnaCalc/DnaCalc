# DNA Calc Ecosystem — 4-Pass Baseline Review (2026-12-25)

Independent, read-only, 4-pass hierarchical review of the DNA Calc Rust stack and its cross-platform realizations across **121 crates (~1.14M LOC)**.

Each finding has an answer in the [response](../2026-12-25-baseline-review-response/README.md).

## Audited Revisions

| Repository | Audited Commit | Crates | Scope |
|---|---:|---:|---|
| `DnaCalc/DnaCalc` | `b05b5053` | 76 | Core calc (`calc-value`, `calc-catalogue`, `calc-func`, `calc-fml`, `calc-engine`, `calc-doc*`, `calc-xml`), host/FFI/COM/XLL/JS/VBA bridge, skin/UI/WASM/desktop/CLI/TUI apps, `calc-platform-desktop`, tooling |
| `DnaCalc/CalcVBA` | `23401755` | 39 | Compiler frontend, IR/OVBA, VM3, Cranelift JIT, AOT/PE/WASM codegen, runtime/automation/COM/HAL, debug agent, DAP, service |
| `DnaCalc/CalcForms` | `cd7c5016` | 6 | Control-blind PAL, Win/Web backends, CalcVBA adapter, MS-OFORMS parser/codegen, headless runner, bootstrap |

*(Note: At the time of review, `DnaCalc/Cargo.lock` pinned `CalcVBA@94111d37` and `CalcForms@b99f5fac`.)*

## Reading Order

1. **[Pass 4 — Executive Synthesis & Remediation Plan](pass4-executive-synthesis.md)** *(start here)* — Overall verdict (`BLOCK RELEASE`), scorecard, Top 5 highest-risk clusters, deduplicated root-cause register, 9 dependency-ordered PR milestones, and blind spots / verification gaps.
2. **[Pass 3 — Concurrency, Async & Cross-Boundary Summary](pass3-cross-boundary-summary.md)** — 5 seam audits (48 cross-boundary findings) and verification ledger for all 113 Cross-Crate Assumptions logged in Pass 2.
3. **[Pass 1 — Architecture & Attack Surface Cartography](pass1-cartography.md)** — Workspace topology, trust boundaries, hotspot map, and the 16-slice audit queue.

## Detailed Pass Reports

### Pass 1 — Domain Cartographies (`pass1/`)
- [1a-core-calc.md](pass1/1a-core-calc.md) — Core Calculation & Document Stack
- [1b-host-ffi-vba-bridge.md](pass1/1b-host-ffi-vba-bridge.md) — Host, Object Model, FFI, XLL, COM, JS, Surrogate & VBA Bridge
- [1c-apps-skins-platform.md](pass1/1c-apps-skins-platform.md) — Cross-Platform Desktop, Skins, Rendering, Forms Integration & Apps
- [1d-calcvba.md](pass1/1d-calcvba.md) — CalcVBA Workspace (39 crates)
- [1e-calcforms-and-deps.md](pass1/1e-calcforms-and-deps.md) — CalcForms, Cross-Repo Pin Drift, Tooling & Third-Party Dependencies

### Pass 2 — Deep Correctness & Systems Audits (`pass2/`)
- [p2-01-calc-func-value.md](pass2/p2-01-calc-func-value.md) — `calc-func`, `calc-value`, `calc-catalogue`
- [p2-02-calc-doc-xml-verdict.md](pass2/p2-02-calc-doc-xml-verdict.md) — `calc-doc`, `calc-xml`, `calc-doc-model`, `calc-verdict`
- [p2-03-fml-engine.md](pass2/p2-03-fml-engine.md) — `calc-fml`, `calc-engine`, `calc-formula-kernel`, `calc-formula-host`
- [p2-04-ffi-com-host.md](pass2/p2-04-ffi-com-host.md) — `calc-ffi-functions`, `calc-ffi-formulas`, `calc-hosting-ffi`, `calc-com-host`
- [p2-05-xll-addin-surrogate.md](pass2/p2-05-xll-addin-surrogate.md) — `calc-xll-*`, `calc-addin-host`, `calc-surrogate-wire`
- [p2-06-host-vba-js.md](pass2/p2-06-host-vba-js.md) — `calc-host`, `calc-object-model`, `calc-macro-security`, `calc-vba*`, `calc-js-host`, `calc-office-js`
- [p2-07-desktop-platform-servers.md](pass2/p2-07-desktop-platform-servers.md) — `calc-platform-desktop`, `dna-calc-desktop`, `dnacalc`, `dna-onecalc-desktop`, `calc-form-pane`
- [p2-08-skins-ui-rendering.md](pass2/p2-08-skins-ui-rendering.md) — `calc-skin*`, `dna-grid`, `dna-kit`, `dna-shell`, `dna-calc-preview*`, `dna-ext-sdk`, `dna-terminal`, `dna-forms`, rendering crates
- [p2-09-calcvba-automation-runtime.md](pass2/p2-09-calcvba-automation-runtime.md) — `calcvba-automation`, `calcvba-runtime`
- [p2-10-calcvba-jit-abi-coroutines.md](pass2/p2-10-calcvba-jit-abi-coroutines.md) — `calcvba-jit` (ABI/coroutines), `calcvba-rt-abi`, `calcvba-wasm-code`
- [p2-11-calcvba-com-aot.md](pass2/p2-11-calcvba-com-aot.md) — `calcvba-com`, `calcvba-comhost`, `calcvba-native-template`, `calcvba-pe`, `calcvba-aot`, `calcvba-build`
- [p2-12-calcvba-hal-engine-vm3.md](pass2/p2-12-calcvba-hal-engine-vm3.md) — `calcvba-hal`, `calcvba-engine`, `calcvba-host*`, `calcvba-vm3`, `tools/calcvba-excel`
- [p2-13-calcvba-compiler-services.md](pass2/p2-13-calcvba-compiler-services.md) — `calcvba-jit` (lowering/defer/native), `calcvba-syntax`, `calcvba-bind`, `calcvba-ir`, `calcvba-eval`, `calcvba-lib`, `calcvba-ovba`, `calcvba-service`, `calcvba-debug-*`, `calcvba-dap`
- [p2-14-calcforms-pal-runtime.md](pass2/p2-14-calcforms-pal-runtime.md) — `calcforms-pal`, `calcforms-calcvba-adapter` (`surface`, `session`, `runtime`)
- [p2-15-calcforms-backends.md](pass2/p2-15-calcforms-backends.md) — `calcforms-calcvba-adapter` (`designer`, `office`, `sheet`), `calcforms-pal-win`, `calcforms-pal-web`, `calcforms-bootstrap`, `calcforms-headless-runner`
- [p2-16-tooling-deps-pins.md](pass2/p2-16-tooling-deps-pins.md) — Cross-repo pin drift, `tools/com-descriptor`, `calc-oracle-excel`, `touchstone-client`, `xtask-harness`, third-party dependencies

### Pass 3 — Cross-Boundary Seam Audits (`pass3/`)
- [p3-a-core-calc-doc.md](pass3/p3-a-core-calc-doc.md) — Seam 3A: Core Calculation & Document Pipeline
- [p3-b-host-ffi-com-xll.md](pass3/p3-b-host-ffi-com-xll.md) — Seam 3B: Host, COM, XLL, Add-in, Surrogate & FFI Boundary
- [p3-c-calcvba-seams.md](pass3/p3-c-calcvba-seams.md) — Seam 3C: CalcVBA Internal Concurrency, Coroutines, COM, JIT, HAL & Services
- [p3-d-vba-forms-crossrepo.md](pass3/p3-d-vba-forms-crossrepo.md) — Seam 3D: DNA Calc ↔ CalcVBA ↔ CalcForms Cross-Repo Runtime & Forms Seam
- [p3-e-apps-skin-webview.md](pass3/p3-e-apps-skin-webview.md) — Seam 3E: Cross-Platform App, Skin Wire, Desktop WebView, Loopback/MCP Servers & JS/Office.js
