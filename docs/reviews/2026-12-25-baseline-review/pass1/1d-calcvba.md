# Pass 1 Architecture & Attack Surface Cartography — CalcVBA Workspace

**Repository:** `CalcVBA` (39 Cargo workspace members, Rust edition 2024, `v0.1.2`)
**Scope:** Full workspace read-only architectural mapping, trust/IO boundary inventory, `unsafe`/concurrency/`Drop`/wire/panic surface audit, and Pass 2/3 prioritized audit queue.
**Lint Baseline (`CalcVBA/Cargo.toml:55-68`):**
- `unsafe_op_in_unsafe_fn = "deny"` (overridden via `#![allow(unsafe_op_in_unsafe_fn)]` in 5 production COM/typelib/comhost files and per-function allows in 5 more `calcvba-com` files)
- `clippy::undocumented_unsafe_blocks = "deny"` (enforced on all production code; `allow` appears only on `mod tests`)
- `clippy::dbg_macro = "deny"`, `clippy::todo = "deny"`, `clippy::unwrap_used = "allow"` (ratchet pending)
- `#![forbid(unsafe_code)]` declared in 3 crates: `calcvba-ovba` (`crates/calcvba-ovba/src/lib.rs:11`), `calcvba-office` (`crates/calcvba-office/src/lib.rs:3`), `calcvba-com-matrix` (`crates/calcvba-com-matrix/src/lib.rs:13`).

---

## 1. Workspace Inventory & Dependency DAG (All 39 Crates)

Total production (`src/`, excluding inline `#[cfg(test)]` blocks) `unsafe` keyword count: **5,142** across 22 crates (17 crates have 0 `unsafe` in `src/`). Total `src/` LOC across workspace: **~404,000 lines**.

### 1.1 Crate Map by Architectural Layer

| Layer | Crate | `src/` LOC | `unsafe` (`src/` non-test / all) | Direct Internal Workspace Dependencies |
|---|---|---:|---:|---|
| **Value & ABI Foundation** | `calcvba-automation` | 20,975 | 570 / 1,146 | *(leaf)* |
| | `calcvba-diagnostics` | 430 | 0 / 0 | *(leaf)* |
| | `calcvba-runtime` | 24,776 | 536 / 779 | `automation` |
| | `calcvba-host-api` | 3,258 | 114 / 127 | `runtime` |
| **COM & Host Platform** | `calcvba-com` | 45,313 | 985 / 1,781 | `diagnostics`, `host-api`, `runtime` |
| | `calcvba-bundle` | 4,670 | 0 / 0 | `com`, `runtime` |
| | `calcvba-eval` | 3,717 | 2 / 9 | `bundle`, `runtime` |
| | `calcvba-hal` | 39,960 | 327 / 359 | `bundle`, `com`, `diagnostics`, `eval`, `host-api`, `runtime` |
| **Frontend / Compiler / Container** | `calcvba-ovba` | 2,718 | 0 / 7 | *(leaf, `#![forbid(unsafe_code)]`, wasm32-safe)* |
| | `calcvba-syntax` | 8,771 | 0 / 0 | `diagnostics` |
| | `calcvba-symbol` | 23,739 | 0 / 0 | `bundle`, `com`, `diagnostics`, `runtime`, `syntax` |
| | `calcvba-project` | 5,246 | 0 / 0 | `diagnostics`, `runtime`, `symbol`, `syntax` |
| | `calcvba-office` | 2,311 | 0 / 0 | `ovba`, `project`, `symbol` (`#![forbid(unsafe_code)]`) |
| | `calcvba-ir` | 15,711 | 0 / 0 | `bundle`, `com` |
| | `calcvba-oxir` | 3 | 0 / 0 | `ir` *(compat re-export)* |
| | `calcvba-bind` | 22,142 | 0 / 0 | `bundle`, `com`, `diagnostics`, `ir`, `runtime`, `symbol`, `syntax` |
| **Runtime Library & Execution** | `calcvba-lib` | 12,466 | 2 / 6 | `bundle`, `com`, `hal`, `ir`, `runtime` |
| | `calcvba-rt-abi` | 16,703 | 523 / 703 | `bundle`, `com`, `eval`, `hal`, `host-api`, `ir`, `lib`, `runtime` |
| | `calcvba-vm3` | 19,537 | 15 / 52 | `bundle`, `com`, `eval`, `hal`, `host-api`, `ir`, `lib`, `rt-abi`, `runtime` |
| | `calcvba-wasm-code` | 3,730 | 3 / 9 | *(leaf; Cranelift IR -> Wasm emitter + JSPI coroutine glue)* |
| | `calcvba-jit` | 65,898 | 1,152 / 1,195 | `automation`, `bundle`, `com`, `eval`, `hal`, `host-api`, `ir`, `lib`, `rt-abi`, `runtime`, `wasm-code` |
| **AOT / Native Templates / Packaging** | `calcvba-pe` | 2,043 | 0* / 7 | *(leaf; 1 comment match in `elf.rs:334`, 0 unsafe blocks in `src/`)* |
| | `calcvba-aot` | 550 | 0 / 1 | `pe` |
| | `calcvba-native-template` | 8,120 | 586 / 590 | `automation`, `bundle`, `com`, `eval`, `hal`, `host-api`, `ir`, `lib`, `rt-abi`, `runtime` |
| | `calcvba-build` | 6,516 | 67 / 414 | `aot`, `bind`, `bundle`, `com`, `diagnostics`, `ir`, `jit`, `pe`, `project`, `rt-abi`, `runtime`, `symbol` |
| **Hosting & Embedding** | `calcvba-engine` | 2,936 | 6 / 73 | `bind`, `bundle`, `com`, `diagnostics`, `hal`, `ir`, `jit`, `lib`, `rt-abi`, `runtime`, `symbol`, `vm3` |
| | `calcvba-comhost` | 824 | 48 / 48 | `build`, `engine`, `runtime` |
| | `calcvba-host` | 7,761 | 51 / 218 | `bind`, `bundle`, `com`, `eval`, `hal`, `host-api`, `ir`, `jit`, `lib`, `project`, `rt-abi`, `runtime`, `symbol`, `vm3`, `wasm-code` |
| **Debug / LSP / Services / CLI** | `calcvba-debug-wire` | 847 | 0 / 0 | *(leaf)* |
| | `calcvba-dap` | 2,410 | 0 / 0 | `debug-wire` |
| | `calcvba-debug-agent` | 4,522 | 2 / 2 | `bind`, `bundle`, `debug-wire`, `hal`, `host`, `ir`, `runtime`, `vm3` |
| | `calcvba-language-service` | 7,134 | 0 / 0 | `bind`, `bundle`, `com`, `diagnostics`, `office`, `project`, `symbol`, `syntax` |
| | `calcvba-service` | 3,791 | 23 / 27 | `com`, `hal`, `host`, `language-service`, `runtime`, `skills`, `symbol`, `syntax` |
| | `calcvba-cli` | 1,965 | 0 / 0 | `bind`, `build`, `dap`, `debug-agent`, `debug-wire`, `diagnostics`, `engine`, `hal`, `host`, `ir`, `language-service`, `lib`, `office`, `project`, `runtime`, `symbol` |
| **Verification & Tools** | `calcvba-com-matrix` | 966 | 0 / 0 | *(leaf, `#![forbid(unsafe_code)]`)* |
| | `calcvba-differential` | 30,888 | 1 / 34 | `com`, `engine`, `hal`, `ir`, `jit`, `runtime`, `symbol`, `vm3`, `wasm-code` |
| | `tools/calcvba-skills` | 7,896 | 6 / 35 | `bind`, `com`, `diagnostics`, `language-service`, `office`, `project`, `symbol`, `syntax` |
| | `tools/calcvba-udf` | 642 | 0 / 10 | `bind`, `build`, `bundle`, `project`, `symbol`, `syntax` |
| | `tools/calcvba-excel` | 3,744 | 122 / 136 | `bundle`, `debug-agent`, `engine`, `hal`, `host`, `ir`, `lib`, `project`, `runtime`, `symbol` |

### 1.2 Compilation, Packaging & Execution Pipelines

```text
Untrusted Inputs:
  .xlsm/.xlsb/.xlam/.xls/vbaProject.bin ──▶ calcvba-office ──▶ calcvba-ovba (CFB + MS-OVBA decompress + dir)
  .bas/.cls/.frm/.basproj/.vbp          ──▶ calcvba-project
  COM TypeLibs (.tlb/.olb/.dll)         ──▶ calcvba-com (windows_typelib_loader.rs)
                    │
                    ▼
Frontend (parallel-capable, 0 unsafe):
  calcvba-syntax (lossless CST) ──▶ calcvba-symbol (conditional comp, decls, refs)
                                ──▶ calcvba-bind (typed CoreProgram)
                                ──▶ calcvba-ir (typed CFG CalcProgram + CalcImage .oxi)
                    │
        ┌───────────┼──────────────────────┬────────────────────────┐
        ▼           ▼                      ▼                        ▼
   calcvba-vm3   calcvba-jit          calcvba-jit (wasm)       calcvba-build + calcvba-aot + calcvba-pe
   (Interpreter) (Cranelift native)   (calcvba-wasm-code)      (PE32+ / ELF patching of calcvba-native-template)
        │           │                      │                        │
        └─────┬─────┘                      │                        ▼
              ▼                            ▼                   NativeLibrary (.dll/.so), Exe, ComExe,
    calcvba-rt-abi + calcvba-eval     Browser/JSPI             ComLibrary (.so dual-vtable in-proc COM),
    calcvba-lib + calcvba-runtime     (calcvba-host/           ComServer (calcvba-comhost DLL + TLB + .oxi)
    calcvba-automation                 browser_worker.rs)
              │
              ▼
    calcvba-hal (PolicyHost capability gate -> StandardHostServices / Browser / Null / WASI)
              │
              ▼
    OS / COM / Native FFI (calcvba-com libffi/vtable/IDispatch, win32_declare/dynlink, FS, Process)
```

---

## 2. Trust & I/O Boundaries

| Boundary | Entry Points / Crates | Exposure & Guard Status |
|---|---|---|
| **Office / OVBA Binary Containers** | `calcvba-ovba` (`cfb.rs`, `compress.rs`, `directory.rs`, `project.rs`), `calcvba-office` (`storage.rs`, `folder.rs`) | `#![forbid(unsafe_code)]`. Enforces decompression budgets (`Limits`: 4 MiB dir, 4 MiB module, 1024 modules, 32 MiB total at `crates/calcvba-ovba/src/project.rs:60-65`) and ZIP `take(limit+1)` (`crates/calcvba-office/src/storage.rs:208`). Refuses locked/encrypted projects. Residual check: non-test `.unwrap()` calls in `storage.rs:82,897,968`, `folder.rs:75,101`, `cfb.rs:220`. |
| **Serialized IR (`.oxi` / `CalcImage` & `packed`)** | `calcvba-ir/src/image.rs`, `calcvba-ir/src/packed.rs` | `CalcImage::from_bytes` (`image.rs:141-157`) enforces `MAX_OX_IMAGE_BYTES = 256 MiB`, `MAX_OX_IMAGE_PROGRAMS = 4096`, JSON depth limit, and runs structural verifier (`verify_program`). Note: `rkyv` is declared in `calcvba-automation` (`value_types.rs:14-16,65-67,88-90,153-155`) and `calcvba-runtime` Cargo.toml, NOT used for `.oxi` deserialization; no `rkyv::access_unchecked` sites exist. |
| **Native `Declare` FFI & Dynamic Loading** | `calcvba-hal/src/adapters/standard/declare.rs`, `dynlink.rs`, `win32_declare.rs`; `calcvba-com/src/windows_ffi_bridge.rs`; `calcvba-runtime/src/callback_thunks/` | Gated by `PolicyHost` (`Capability::Ffi`, `crates/calcvba-hal/src/capability.rs:51`). Loads arbitrary DLLs/SOs via `LoadLibraryW`/`dlopen` (`windows_ffi_bridge.rs:294,350,590,736`) and invokes via `libffi` or raw `transmute` 0..6-arg integer-register dispatch (`windows_ffi_bridge.rs:861-867`). `AddressOf` callback thunks allocate executable closures (`callback_thunks/linux.rs`, Windows thunks). Any ABI/signature mismatch in VBA `Declare` is immediate UB/memory corruption. |
| **COM / IDispatch / VTable / TypeLib / Events** | `calcvba-com` (`windows_vtable.rs`, `windows_invoke.rs`, `windows_typelib_loader.rs`, `windows_variant.rs`, `windows_connection_point.rs`, `late_dispatch.rs`), `calcvba-runtime/src/class_dispatch*.rs`, `calcvba-comhost`, `calcvba-native-template/src/{server,com_library}.rs` | Gated by `Capability::ComActivate` (`capability.rs:52`). Raw `IUnknown`/`IDispatch`/`ITypeInfo`/`IConnectionPoint`/`IRecordInfo` vtable calls, raw `VARIANT` `[u8; WIRE_SIZE]` transmutes (`automation.rs:345`, `automation/early.rs:612,670,732`), out-of-process PSOAInterface registry probing (`windows_runtime_state.rs:51-59`), incoming COM calls & callbacks from foreign threads. |
| **HAL Filesystem, Process, Registry, Env** | `calcvba-hal/src/adapters/standard/` (`filesystem.rs`, `process.rs`, `mod.rs`, `windows_paths.rs`, `settings_registry.rs`, `builtin_com/{fso,wsh_shell,ado_stream,xml,dotnet}.rs`) | Gated by `PolicyHost` (`FsRead`, `FsWrite`, `Process`, `Env`, `Settings`, `Network`). `Shell` spawns `cmd` / `sh -c` (`standard/mod.rs:1161,1168,1176`) or mapped programs (`process.rs:518`). `builtin_com` exposes FSO, WshShell, ADODB.Stream, MSXML, and .NET collections — high-value audit target for policy bypasses or path canonicalization escapes (`windows_paths.rs`). |
| **PE32+ / ELF Template Patching** | `calcvba-pe/src/{lib,image,elf,manifest}.rs`, `calcvba-aot/src/lib.rs`, `calcvba-build/src/` | Patches compiled Cranelift code, unwind info, exports, and DIR64/ELF relocations directly into shipped PE/ELF binaries without a linker. Verified against `HELPER_ABI` hash (`pe/src/lib.rs:69`). |
| **Debug Wire & DAP** | `calcvba-debug-wire/src/lib.rs`, `calcvba-debug-agent/src/transport.rs`, `calcvba-dap/src/{lib,framing}.rs` | Loopback-only TCP (`transport.rs:215`), 10s handshake timeout (`224`), `MAX_FRAME = 16 MiB` (`debug-wire/src/lib.rs:22`), optional bearer token (`transport.rs:183,263-264`, non-constant-time equality; `None` permits unauthenticated local attach). DAP `framing.rs:11-58` caps headers at 4 KiB and body at 64 MiB, with byte-by-byte UTF-16 length fallback loop (`48-58`). |
| **Local IPC Service (`calcvba-service`)** | `calcvba-service/src/{listen,server,run,bridge}.rs`, `tools/calcvba-skills/src/service.rs` | Unix domain socket or Windows named pipe (`PIPE_REJECT_REMOTE_CLIENTS` + user-SID SDDL). **Hotspots:** (1) `read_lines` (`listen.rs:256-266`) uses `BufReader::lines()` with **no line-length cap** (local OOM DoS); (2) `accept` (`listen.rs:232-254`) spawns 2 threads per connection with **no connection cap**; (3) Unix `bind` (`listen.rs:304-306`) calls `UnixListener::bind` then `set_permissions(0o600)` (umask TOCTOU window). |
| **Browser / WASM FFI Boundary** | `calcvba-host/src/browser_worker.rs`, `calcvba-wasm-code/src/{lib,coroutine,stack}.rs` | Raw pointer+len ownership transfer (`calcvba_source_alloc`/`calcvba_run_source` via `Box::from_raw(slice_from_raw_parts_mut)` at `browser_worker.rs:82-123`). JSPI stack switching mutates Rust's linear-memory `__stack_pointer` (`wasm-code/src/coroutine.rs:10,56-68,124-158`). |

---

## 3. High-Risk Zones & Verified Evidence

### 3.1 `SAFETY: ASSUMPTION` & Documented Soundness Residuals

1. **The Sole Remaining `SAFETY: ASSUMPTION` Site — `CalcVBA/crates/calcvba-automation/src/safe_array.rs:278-293`:**
   - `unsafe impl Send for SafeArray {}` (`:287`) and `unsafe impl Sync for SafeArray {}` (`:293`).
   - Explicit assumption: scalar/BStr elements move freely across threads, **but** `VT_DISPATCH`/`VT_UNKNOWN` elements holding project `CompatObjectBase` instances park zero-refcount objects in a `thread_local!` termination queue / touch `Cell` state (`compat_release` in `object_ref.rs`). Soundness relies on callers never dropping object-bearing `SafeArray`s off the owning VBA thread — a contract the type system does not enforce.
2. **Related Cross-Thread Drop Residual (`W1-com-007`) — `CalcVBA/crates/calcvba-com/src/runtime_state.rs:331-355`:**
   - `unsafe impl Send/Sync for ComEventCallbackValue {}` (`:351, :355`). Explicitly notes that dropping an `ObjectRef`-bearing `Variant` on a foreign thread strands/leaks or violates TLS assumptions if the last strong `Arc<Mutex<WindowsComClientState>>` is dropped off the VM thread (mitigated for sinks via `Weak`, residual remains for host callers).
   - Note: `calcvba-runtime/src/object_owner.rs:1-48` now implements an `Arc<OwnerTerminationChannel>` multi-producer queue (`pending_drops` + `parked`) to route foreign-thread final releases back to the owning thread — Pass 2 must verify whether `safe_array.rs:278` and `runtime_state.rs:336` comments are stale or if legacy `compat_release` / ambient-channel paths still misroute foreign drops!

### 3.2 Categorized `unsafe` Surface (5,142 Non-Test Occurrences)

| Cluster | Primary Files (exact paths) | Non-Test `unsafe` | Key Hazards |
|---|---|---:|---|
| **1. JIT Runtime ABI, Helpers & Stackful Coroutines** | `calcvba-jit/src/helpers.rs` (839), `runtime.rs` (107), `plain.rs` (106), `code.rs`, `code/ahead.rs`, `code/large.rs`, `typed.rs`, `waiting.rs`, `coroutine.rs` | 1,152 | 104 `extern "C"` helpers; 88 use `status_guard` (`runtime.rs:1843`) and 5 use `catch_unwind`, leaving **11 unguarded `extern "C"` helpers** (`helpers.rs:1788,1823,1864,1899,1904,1912,1978,1982,2293,10209,10221`) where any panic is UB across Cranelift frames (`rt_jit_settle_slot`, `rt_jit_reference`, `rt_jit_parameter_cell`, `rt_jit_unwind`, etc.). Raw `transmute` of JIT code pointers (`code.rs:362`, `code/ahead.rs:283`, `code/large.rs:117,199`). `corosensei` 8 MiB stackful coroutines (`coroutine.rs:10,68` `force_reset`) + lifetime erasure `transmute::<Box<dyn FnOnce() + 'a>, Box<dyn FnOnce()>>` (`waiting.rs:81`). |
| **2. Windows/Portable COM & TypeLib Interop** | `calcvba-com/src/windows_typelib_loader.rs` (229), `windows_vtable.rs` (200), `windows_variant.rs` (172), `windows_invoke.rs` (79), `late_dispatch.rs` (69), `windows_bridge.rs` (49), `windows_client.rs` (42), `windows_ffi_bridge.rs` (41), `windows_connection_point*.rs` (72), `typed_slots*.rs` | 985 | Module-level `#![allow(unsafe_op_in_unsafe_fn)]` in `windows_runtime_state.rs:1`, `windows_typelib_loader.rs:1-2` (also `allow(clippy::not_unsafe_ptr_arg_deref)`), `windows_ffi_bridge.rs:1`, plus 69 per-fn allows in `windows_variant.rs`, `windows_invoke.rs`, `windows_connection_point.rs`, `windows_client.rs`. Raw `VARIANT` <-> `[u8; WIRE_SIZE]` transmutes (`automation.rs:345`, `early.rs:612,670,732`). Raw `i64` fn-ptr transmute dispatch (`windows_ffi_bridge.rs:861-867`) alongside `libffi`. `Box::leak` of `RuntimeClassDescriptor` in `typelib.rs:793-891`. |
| **3. Native AOT Runtime Templates (PE & ELF)** | `calcvba-native-template/src/values.rs` (118), `linux/values.rs` (94), `com_library.rs` (50), `execution.rs` (48), `server.rs` (46), `services.rs` (45), `lib.rs` (40), `members.rs` (37), `linux/services.rs` (32) | 586 | Patched directly into standalone DLL/SO/EXE/ComExe/ComLibrary binaries. Global `AtomicPtr<Server>` (`com_library.rs:148`, never freed), `transmute` of entry table pointers (`com_library.rs:278`, `server.rs:445-505`, `exe_main.rs:59`). `server.rs` has 23 `extern "system"` COM exports with **0 `catch_unwind` calls** (panic across COM ABI = immediate UB/abort). |
| **4. Automation Carriers (`VARIANT`, `SAFEARRAY`, `BSTR`, `BRECORD`)** | `calcvba-automation/src/safe_array.rs` (355), `automation_record.rs` (233), `vba_record.rs` (129), `variant.rs` (122), `oleaut.rs` (101), `com.rs` (64), `com_record.rs` (54), `bstr.rs` (51) | 570 | Custom allocator/layout matching Windows `oleaut32` on non-Windows (`safe_array.rs`, `bstr.rs`, `oleaut.rs`). `SAFETY: ASSUMPTION` on `SafeArray: Send` (`safe_array.rs:278-287`). Manual `Drop` + rollback guards (`SafeArrayRollbackGuard`, `StagedAutomationRecord`, `RecordInfoGuard`, `ArrayLock`, `OwnedFieldBuffer`). |
| **5. Project Object Model, Dual VTables & `IDispatch`** | `calcvba-runtime/src/class_dispatch.rs` (266), `class_dispatch/{connection_point,type_info,slot_thunks,error_info,implements}.rs`, `object_ref.rs` (102), `pointer_helpers.rs`, `callback_thunks*.rs`, `events.rs` | 536 | `CompatObjectBase` manual COM refcounting + dual vtables + `Implements` secondary vtables (`CLASS_DUAL_VTBLS`, `IMPL_VTBLS`, `COMPILED_SLOTS`, `CLASS_TYPE_INFOS` via `OnceLock<Mutex<HashMap>>` + `Box::leak` of vtables/TypeInfos/descriptors). `class_dispatch.rs` has 32 `extern "system"`/`extern "C"` vtable fns — only `slot_thunks.rs:175` uses `catch_unwind`; audit all direct `IUnknown`/`IDispatch`/`IConnectionPoint` thunks for unwind safety. Lifetime erasure in `events.rs:156,188` (`NonNull<dyn EventExecutor/MemberInvoker>`). |
| **6. Shared VM3/JIT Helper ABI & Physical Slots** | `calcvba-rt-abi/src/lib.rs` (391), `host_entry/activation.rs` (174), `host_entry/member.rs` (38) | 523 | 70 `extern "C"` functions in `lib.rs` (guarded by `catch_unwind` at `lib.rs:1068`), 51 raw-ptr/transmute sites. Unboxed physical slot activation frames (`host_entry/activation.rs`) with custom `Drop` (`activation.rs:760`). |
| **7. HAL Native OS & Declare Adapters** | `calcvba-hal/src/adapters/standard/win32_declare.rs` (209), `dynlink.rs`, `declare.rs`, `win32_*.rs`, `settings_registry.rs` | 327 | 70 `extern` Win32/Declare ABI sites; `NativeByRefStorage` (`dynlink.rs:1106`) and `AnsiCell` (`declare.rs:559`) copyback lifetime management. |
| **8. In-Process Excel/XLL, Host API, ComHost, Build, VM3, Engine** | `tools/calcvba-excel/src/{xll,abi}.rs` (122), `calcvba-host-api/src/object*.rs` (114), `calcvba-build/src/oleaut_typelib.rs` (67), `calcvba-host/src/{lib,browser_worker,typed_stack}.rs` (51), `calcvba-comhost/src/lib.rs` (48), `calcvba-service/src/listen.rs` (23), `calcvba-vm3/src/{lib,typed,debug}.rs` (15), `calcvba-engine/src/{engine,default_instances}.rs` (6), `calcvba-eval/src/real/x87.rs` (2) | 451 | **Notable hotspots:** `calcvba-comhost/src/lib.rs:136` `static mut MODULE_HANDLE` + 26 `extern "system"` exports with **0 `catch_unwind`** + `#![allow(unsafe_op_in_unsafe_fn)]`; `calcvba-vm3/src/debug.rs:1635,1704,2097,2780` lifetime extension `Arc::as_ptr` -> `&'h CalcProgram`; `calcvba-engine/src/engine.rs:1305-1316` unconditional `Box::leak` of `CalcProgram`, `HostServices`, and `CompiledImage` per `prepare_image_session`; `calcvba-eval/src/real/x87.rs:56` raw x87 inline `asm!` FPU control-word manipulation. |

### 3.3 Interior Mutability, Global State, TLS & Thread Affinity

**Invariant (`AGENTS.md` / `ARCHITECTURE.md`):** *"Runtime execution and callbacks belong on the owning VBA thread. Compiler work may run in parallel."*

- **`static mut` in Production Code (1 site, plus 2 in test fixture):**
  - `crates/calcvba-comhost/src/lib.rs:136`: `static mut MODULE_HANDLE: HMODULE = ptr::null_mut();` (set in `DllMain`, read in `DllRegisterServer`/artifact path resolution — audit for Rust 2024 shared/mut ref soundness and concurrent reads).
  - `crates/calcvba-com/src/fixtures/windows_test_dispatch.rs:163-164`: `TEST_BYREF_I32_RESULT`, `TEST_BYREF_I32_ARRAY_RESULT`.
- **Unbounded Process-Global Caches & `Box::leak` Memory Growth:**
  - `crates/calcvba-engine/src/engine.rs:1305-1316`: `prepare_image_session` leaks `programs`, `host_services`, and `CompiledImage` (Cranelift executable memory!) via `Box::leak` on every session creation — never freed on `ProjectRuntimeSession` drop!
  - `crates/calcvba-runtime/src/class_descriptor.rs:193-194,228-669`: `CACHE: OnceLock<Mutex<HashMap<RuntimeClassSpec, &'static RuntimeClassDescriptor>>>` leaks descriptors permanently.
  - `crates/calcvba-runtime/src/class_dispatch.rs:76,85,250`, `implements.rs:49,155`, `type_info.rs:70,90-404`: global `OnceLock<Mutex<HashMap<...>>>` tables keyed by raw pointer address (`usize`) of leaked descriptors — safe only while descriptors are leaked (`'static`), but unbounded across dynamic reloads if specs vary.
  - `crates/calcvba-com/src/typelib.rs:793-891`: leaks COM type descriptors via `Box::leak`.
  - `crates/calcvba-native-template/src/com_library.rs:148`: `static SERVER: AtomicPtr<Server>` built once on first `DllGetClassObject`, never freed.
- **Dense `thread_local!` Runtime Contexts (26+ production TLS slots):**
  - Ownership & lifecycle: `calcvba-runtime/src/object_owner.rs:116-122` (`PARKED_TERMINATION_HOOK`, `AMBIENT_CHANNEL`, `AMBIENT_INVOKER`, `CURRENT_OWNER`), `calcvba-runtime/src/events.rs:138`, `callback_thunks.rs:96`.
  - Automation & COM: `calcvba-automation/src/{bstr.rs:13, oleaut.rs:599, safe_array.rs:62, vba_record.rs:163, live_counters.rs:53}`, `calcvba-com/src/{access_policy.rs:5, automation/early.rs:208, route.rs:117}`.
  - JIT & Coroutines: `calcvba-jit/src/{coroutine.rs:12, waiting.rs:34, stack_guard.rs:18}`, `calcvba-wasm-code/src/{lib.rs:57, stack.rs:47,117, coroutine.rs:99}`.
  - HAL & Host: `calcvba-hal/src/{capability.rs:533, output_tap.rs:23, wait.rs:19, adapters/standard/mod.rs:1847}`, `calcvba-host-api/src/{native_callback.rs:6, native_callback/sync.rs:13, value.rs:615, invocation.rs:53}`, `calcvba-host/src/lib.rs:648`, `calcvba-comhost/src/lib.rs:187`, `calcvba-native-template/src/{com_library.rs:152, linux/owner.rs:8}`, `tools/calcvba-excel/src/{abi.rs:81, xll.rs:259,558,758,886}`.
  - **Key Risk:** When `calcvba-jit/src/waiting.rs:169-185` parks a coroutine, it explicitly detaches/reattaches `PolicyDepth`, `events` executors, and `wait` scopes — Pass 2 must check whether **any other TLS slots** (e.g., `CURRENT_OWNER`, `ComPolicyScope`, `CodepageGuard`, `calendar`, `regional`, `native_callback`, `LastDllError`, `ThreadErrorInfoSlot`) leak or alias across interleaved parked coroutines on the same thread!
- **Thread Spawning in Production:**
  - Parallel JIT ahead-of-time lowering: `calcvba-jit/src/code/large.rs:181` (compiler-only; verify no runtime/TLS state is touched).
  - Debug agent reader/writer/listener threads: `calcvba-debug-agent/src/transport.rs:129,162,311` (strictly channel-isolated from owning VBA thread).
  - Service listener/reader/writer/bridge threads: `calcvba-service/src/{listen.rs:73,121,246, bridge.rs:52}` (requests serialized onto main thread; unbounded connection threads).
  - HAL process wait/pipe reader: `calcvba-hal/src/adapters/standard/process.rs:1107`.
- **Thread-Affinity Enforcement Points:**
  - `calcvba-native-template/src/linux/owner.rs:8` & Windows DLL entry: binds to first calling thread; foreign threads get error `1444` / `E_WRONG_THREAD` (`RPC_E_WRONG_THREAD`).
  - `calcvba-comhost/src/lib.rs:187` (`SESSION` TLS) & `tools/calcvba-excel/src/abi.rs`: owning-thread check returning `RPC_E_WRONG_THREAD`.
  - `calcvba-runtime/src/object_owner.rs:1-100`: `OwnerTerminationChannel` queues foreign-thread final releases onto owning thread.

### 3.4 Custom `Drop` & Resource Teardown Surface (90+ Production `Drop` Impls)

High-stakes teardown chains requiring Pass 2 verification for double-free, leak-on-panic, reentrant `Drop`, and thread-exit TLS destruction ordering:
- **Automation Carriers:** `BStr` (`bstr.rs:362`), `Variant` (`variant.rs:2713`), `SafeArray` (`safe_array.rs:3451`), `BorrowedSafeArray` (`:3438`), `ArrayLock` (`:3596`), `ObjectRef` (`object_ref.rs:74`), `VbaRecord` (`vba_record.rs:1470`), `OwnedFieldBuffer` (`:1587`), `ComRecord` (`com_record.rs:208`), `RecordInfoGuard` (`automation_record.rs:774`), `SafeArrayRollbackGuard` (`:790`), `StagedAutomationRecord` (`:828`), `AutomationVariant` (`:1942`), `AutomationRecordArraySlot` (`:1998`), `ThreadErrorInfoSlot` (`oleaut.rs:589`).
- **JIT / Executable Memory / Coroutines:** `CompiledImage` (`calcvba-jit/src/runtime.rs:875` -> `self.code.release()` freeing `JITModule` RWX/RX pages), `UnpublishedModule` (`lowering.rs:44`), `ResumableEntry` (`typed.rs:16`), `Parked` (`waiting.rs:127` -> resumes coroutine with `given_up=true` to unwind, skips if TLS dying), `Coroutine` (`coroutine.rs:62` -> `unsafe { self.stack.force_reset() }` if not done!), `TypedStack` (`calcvba-host/src/typed_stack.rs:1584`), `Continuation` (`calcvba-host/src/invocation.rs:74`), `Activation` (`calcvba-rt-abi/src/host_entry/activation.rs:760`), `StackVariantBuf` (`calcvba-vm3/src/lib.rs:419`).
- **COM & Native Servers:** `WindowsComClientState` (`windows_runtime_state.rs:99` unadvises connection points & releases app objects), `OwnedComInterface` (`windows_client.rs:122`), `OwnedLibrary` (`windows_ffi_bridge.rs:308,606`), `EventConnection` (`automation/events.rs:251`), `OwnedVariant` (`native-template/src/values.rs:35`), `Apartment`/`Registrations`/`Class` (`native-template/src/server.rs:85,354,363`), `ComPtr<V>` (`calcvba-build/src/oleaut_typelib.rs:503`).

### 3.5 Production Panicking Paths (`unwrap` / `expect` Outside `#[cfg(test)]`)

Across all 39 crates (excluding `tests/`, `*tests.rs`, and inline `#[cfg(test)]` sections): **175 `.unwrap()`** and **400 `.expect()`** across 106 production files.

Top production panic-density hotspots:
1. `crates/calcvba-jit/src/native_values.rs`: **64 `unwrap` + 26 `expect`** (AOT/native codegen `layout.slot(*dst).unwrap()`, `operand_type(...).unwrap()`, `native_impl_index(*native).unwrap()` — any gap between admission and lowering panics the compiler/host).
2. `crates/calcvba-com/src/windows_variant.rs`: **6 `unwrap` + 84 `expect`** (COM VARIANT marshalling at runtime boundary!).
3. `crates/calcvba-jit/src/typed.rs` (23 `expect`), `inline.rs` (20 `expect`), `native.rs` (12 `unwrap` + 7 `expect`), `lowering.rs` (10 `unwrap` + 7 `expect`).
4. `crates/calcvba-vm3/src/debug.rs` (22 `expect`), `typed.rs` (11 `expect`).
5. `crates/calcvba-syntax/src/parser.rs` (16 `expect`) — untrusted VBA source input.
6. `crates/calcvba-host/src/lib.rs` (12 `expect`), `calcvba-rt-abi/src/host_entry/activation.rs` (10 `expect`).
7. `crates/calcvba-wasm-code/src/coroutine.rs` (8 `expect`) — JSPI glue traps.
8. `crates/calcvba-lib/src/regexp.rs` (6 `unwrap` + 1 `expect`) — user-supplied regex patterns.
9. `crates/calcvba-ovba/src/directory.rs` (3 `unwrap`), `cfb.rs:220` (1 `unwrap`), `crates/calcvba-office/src/storage.rs:82,897,968` (3 `unwrap`) — untrusted binary Office inputs.

### 3.6 VM3 vs JIT Parity & No-Fallback Invariant

**Invariant (`AGENTS.md` / `ARCHITECTURE.md`):** *"Keep VM3 and the JIT. Do not hide a JIT failure by falling back to VM3."*
- Confirmed in `calcvba-host/src/provider.rs` and `calcvba-engine/src/engine.rs:1311-1330`: backend selection (`BackendPolicy::Automatic` / explicit `Jit` / `Interpreter`) occurs *before* compilation; `JitEngine::compile_image` errors propagate directly to the host without VM3 fallback.
- **Subtle Deferred-Compilation Risk (`calcvba-jit/src/lowering/defer.rs:1-921`):** To avoid upfront JIT latency, `surely_lowers` (`defer.rs:15`) statically pre-screens procedures to defer Cranelift lowering until first call (`code.rs`). If `defer.rs` is ever *wider* than `lowering.rs` (a bug in the predicate), a procedure will pass image preparation and then **fail to compile lazily at first runtime call** instead of being refused at preparation time. Debug builds validate this on short procedures, but long procedures and release builds rely strictly on `defer.rs` soundness.
- **Frameless Fast-Path Parity (`calcvba-jit/src/frameless.rs`, `plan.rs`, `refine.rs`, `plain.rs`):** Frameless register-only Functions and class methods abandon and re-execute the ordinary form from start on error/budget/stack limit (`ARCHITECTURE.md:149-161`). Pass 2 must verify that frameless functions are *strictly pure* (zero observable side effects before bail-out, exact `Err`/overflow/x87-vs-IEEE754 parity with VM3, and valid class-identity caching at polymorphic call sites).

---

## 4. Prioritized Ordered Audit Queue (Pass 2 & Pass 3)

Ordered by **blast radius × state/unsafe complexity**:

| Priority | Slice ID | Target Crates & Modules | Focus for Pass 2 (Deep Soundness & Security Audit) |
|---:|---|---|---|
| **P0-1** | `2a-automation-carriers` | `calcvba-automation/src/{safe_array,variant,bstr,vba_record,automation_record,com_record,oleaut}.rs` | Resolve `SAFETY: ASSUMPTION` (`safe_array.rs:278`); verify `Send`/`Sync` vs TLS termination; audit non-Windows `oleaut32` allocator layouts, `Drop`/rollback double-free & OOM safety, odd-byte BSTR & SAFEARRAY lock refcounts. |
| **P0-2** | `2b-runtime-objects-dispatch` | `calcvba-runtime/src/{object_ref,object_owner,class_dispatch,class_dispatch/*,events,callback_thunks*,pointer_helpers}.rs` | Audit `CompatObjectBase` refcounting, foreign-thread final release routing (`OwnerTerminationChannel` vs legacy TLS), `Box::leak` descriptor/vtable registries, `extern "system"` unwind safety (`class_dispatch.rs`), `NonNull<dyn EventExecutor/MemberInvoker>` lifetime erasure, and `AddressOf` callback thunk lifetime/ABI. |
| **P0-3** | `2c-jit-abi-coroutines` | `calcvba-jit/src/{helpers,plain,runtime,code,code/*,waiting,coroutine,stack_guard,typed,frameless}.rs`, `calcvba-rt-abi/src/{lib,host_entry/*}.rs`, `calcvba-wasm-code/src/{lib,coroutine,stack}.rs` | Audit the **11 unguarded `extern "C"` JIT helpers** (`helpers.rs:1788..10221`) for panic-across-FFI UB; audit `corosensei` `force_reset`, `waiting.rs:81` lifetime transmute, and TLS detach/reattach completeness across parked stacks; audit `CompiledImage::drop` vs live activations, `frameless.rs` purity/bailout, and WASM JSPI `__stack_pointer` switching. |
| **P0-4** | `2d-com-interop-ffi` | `calcvba-com/src/{windows_vtable,windows_invoke,windows_variant,windows_typelib_loader,windows_ffi_bridge,windows_runtime_state,windows_connection_point*,late_dispatch,runtime_state,automation/*,typed_slots/*}.rs` | Audit the 5 `#![allow(unsafe_op_in_unsafe_fn)]` + `not_unsafe_ptr_arg_deref` files; verify `W1-com-007` (`ComEventCallbackValue` `Send`/`Sync`); audit `VARIANT` `[u8; WIRE_SIZE]` transmutes, `i64` fn-ptr transmute dispatch vs `libffi`, PSOAInterface proxy detection, and 90 `unwrap`/`expect` calls in `windows_variant.rs`. |
| **P1-5** | `2e-native-aot-comhost` | `calcvba-native-template/src/{values,linux/values,com_library,server,execution,services,foreign,linux/owner}.rs`, `calcvba-comhost/src/lib.rs`, `calcvba-pe/src/{lib,image,elf}.rs`, `calcvba-aot/src/lib.rs`, `calcvba-build/src/oleaut_typelib.rs` | Audit missing `catch_unwind` across `extern "system"` COM exports in `comhost/src/lib.rs` (26 exports) and `native-template/src/server.rs` (23 exports); audit `static mut MODULE_HANDLE` (`comhost/src/lib.rs:136`); audit `ComLibrary` `AtomicPtr<Server>` & `DllCanUnloadNow` race with `Class_Terminate`; audit PE/ELF relocation & section patching bounds. |
| **P1-6** | `2f-hal-policy-sandbox` | `calcvba-hal/src/{capability,adapters/standard/{mod,filesystem,process,declare,dynlink,win32_declare,windows_paths,builtin_com/*}}.rs` | Audit `PolicyHost` completeness across all 13 capabilities (especially `builtin_com` FSO/WshShell/ADODB.Stream/MSXML/.NET, `Declare`, and `Shell`); audit `windows_paths.rs` drive/mount traversal & symlink escapes; audit `win32_declare`/`dynlink` `ByRef`/ANSI copyback lifetimes. |
| **P1-7** | `2g-host-engine-vm3-debug` | `calcvba-engine/src/engine.rs`, `calcvba-host/src/{lib,provider,invocation,typed_stack,browser_worker}.rs`, `calcvba-host-api/src/object*.rs`, `calcvba-vm3/src/{lib,typed,debug}.rs`, `tools/calcvba-excel/src/{abi,xll}.rs` | Fix/audit unconditional `Box::leak` of `CompiledImage`/programs in `engine.rs:1305-1316`; audit `calcvba-vm3/src/debug.rs:1635,1704,2097,2780` `&'h CalcProgram` lifetime extension; audit `browser_worker.rs:82-123` WASM raw pointer ownership; audit `calcvba-excel` XLL/Excel C-ABI boundary. |
| **P2-8** | `3a-wire-ipc-parsers` | `calcvba-service/src/{listen,server,run}.rs`, `calcvba-debug-agent/src/{transport,session}.rs`, `calcvba-dap/src/{lib,framing}.rs`, `calcvba-debug-wire/src/lib.rs`, `calcvba-ovba/src/*`, `calcvba-office/src/*`, `calcvba-ir/src/{image,packed,verify}.rs` | Audit `calcvba-service/src/listen.rs` unbounded `read_lines`, unbounded thread-per-connection accept loop, and Unix `bind`+`chmod` TOCTOU; audit `debug-agent` optional-token auth; audit `ovba`/`office` binary parsing `.unwrap()`s and `ir/src/verify.rs` completeness against malicious `.oxi`. |
| **P2-9** | `3b-jit-vm3-parity-codegen` | `calcvba-jit/src/{lowering,lowering/defer,inline,native,native_values,plan,refine}.rs`, `calcvba-eval/src/real/x87.rs`, `calcvba-lib/src/regexp.rs`, `calcvba-syntax/src/parser.rs` | Audit `defer.rs` vs `lowering.rs` admission soundness (prevent runtime JIT compile errors); audit 90 `unwrap`/`expect` in `native_values.rs`; verify `x87.rs:56` inline asm FPU control-word restoration on all paths; verify `regexp.rs` ReDoS/panics and `parser.rs` untrusted input panics. |
