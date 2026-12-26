# Pass 2 Deep Correctness & Systems Audit — Slice P2-04 (C/Wasm FFI Libraries & COM Host)

**Scope Audited:**
- `DnaCalc/crates/calc-ffi-functions/src/` (`lib.rs`, `value.rs`, `page.rs`, `direct.rs`) + `Cargo.toml`, `include/dnacalc_functions.h`
- `DnaCalc/crates/calc-ffi-formulas/src/` (`lib.rs`, `session.rs`) + `Cargo.toml`, `include/dnacalc_formulas.h`
- `DnaCalc/crates/calc-hosting-ffi/src/` (`lib.rs`, `value.rs`, `com.rs`) + `Cargo.toml`, `include/dnacalc.h`
- `DnaCalc/crates/calc-com-host/build.rs`, `generate.rs`, `Cargo.toml`, and `src/` (`lib.rs`, `runtime.rs`, `dispatch.rs`, `values.rs`, `in_process.rs`, `projection.rs`, `automation.rs`, `events.rs`, `typeinfo.rs`, `arguments.rs`, `sysv.rs`, `office.rs`, `office/panes.rs`, `office/ribbon.rs`, `office/vsto.rs`, `rtd_native.rs`, `rtd.rs`, `interfaces.rs`, `application.rs`, `registration.rs`, `ribbon.rs`, `addins.rs`, `addins/native.rs`)

**Summary Counts:**
- **CRITICAL:** 9
- **HIGH:** 6
- **MEDIUM:** 6
- **LOW:** 0
- **Total:** 21

---

## Findings

### [CRITICAL] Unconditional UB: 88-Byte `&Table` Reference Created from 16-Byte C `dna_table` Pointer + Unchecked `rows * columns` Overflow (`DnaCalc/crates/calc-ffi-functions/src/value.rs:57-64, 232-240`)

- **Failure Mechanism:**
  1. The C ABI header (`DnaCalc/crates/calc-ffi-functions/include/dnacalc_functions.h:79-82`) defines `struct dna_table` with only three fields (`uint32_t rows, columns; const dna_value *cells;` — 16 bytes on 64-bit, 12 bytes on 32-bit). C/Python/JS/.NET callers construct stack-allocated 16-byte `dna_table` structs and pass them in `dna_array(&t)` / `dna_range(&t)` (e.g., `DnaCalc/crates/calc-hosting-ffi/examples/mortgage.c:45-46`).
  2. In Rust, `Table` (`value.rs:57-64`) is `#[repr(C)]` with three trailing owned `Vec` fields (`held: Vec<Value>`, `text: Vec<u16>`, `arrays: Vec<Box<Table>>`), making `size_of::<Table>() == 88` bytes on 64-bit (48 bytes on 32-bit).
  3. On every incoming `DNA_ARRAY` or `DNA_RANGE` argument (via `dna_call`, `dna_formula_set`, `dna_answer`, `dna_set`, or `dna_member`), `Value::table` (`value.rs:233`) executes `self.payload.array.as_ref()`, constructing `&Table` from a pointer to a 16-byte allocation. This is immediate Undefined Behavior in Rust's memory model: `&Table` asserts `dereferenceable(88)` across 72 bytes of out-of-bounds caller stack/heap memory and asserts the validity invariants of three `Vec` structs (each containing a `NonNull` pointer, violated whenever adjacent stack/heap bytes are zero).
  4. Additionally, line 238 computes `table.rows as usize * table.columns as usize` without checked arithmetic or an `isize::MAX / size_of::<Value>()` bound before calling `std::slice::from_raw_parts`. On 32-bit targets (`wasm32`, 32-bit Windows `i686`), `rows * columns` overflows `usize` (panicking in debug or wrapping to a small length in release, causing `CalcArray::new(...).expect(...)` at `value.rs:276` to panic); on 64-bit targets, large `rows * columns * 16 > isize::MAX` directly violates `slice::from_raw_parts`'s safety precondition (UB).
- **Code Reference:**
  - `DnaCalc/crates/calc-ffi-functions/src/value.rs:57-64` (`pub struct Table`)
  - `DnaCalc/crates/calc-ffi-functions/src/value.rs:232-240` (`Value::table`: `self.payload.array.as_ref()`, `std::slice::from_raw_parts(table.cells, table.rows as usize * table.columns as usize)`)
  - `DnaCalc/crates/calc-ffi-functions/src/value.rs:276` (`CalcArray::new(shape, cells).expect(...)`)
- **Minimal Fix:**
  Split the 3-field C ABI prefix into `#[repr(C)] pub struct TableHeader { pub rows: u32, pub columns: u32, pub cells: *const Value }`, embed `pub header: TableHeader` as the first field of `Table` (preserving `Table`'s layout for `dna_free`), and have `Value::table` cast `self.payload.array.cast::<TableHeader>().as_ref()` and compute `let len = (header.rows as usize).checked_mul(header.columns as usize).filter(|&n| n <= isize::MAX as usize / size_of::<Value>()).ok_or("an array is too large")?;`.

---

### [CRITICAL] Macro Security Sandbox Escape: `DnaCalc.Application` COM Server Exposes Unchecked `std::fs::read` / `std::fs::write` to `Guarded` VBA Macros (`DnaCalc/crates/calc-hosting-ffi/src/com.rs:63-65, 86-88, 136-153`)

- **Failure Mechanism:**
  1. `com.rs:136-138` states the security boundary for `DnaCalc.Application`: opened workbooks run macros under `MacroSecurity::Guarded` specifically *"without files, programs or other libraries: a script opens files it did not write."*
  2. However, `com.rs:144-146` installs `ApplicationOptions` with:
     - `loader: Some(Rc::new(|path: &str| std::fs::read(path).map_err(|why| why.to_string())))` — completely ignoring the contract documented on `ApplicationOptions::loader` (`DnaCalc/crates/calc-host-vba/src/book.rs:241`: *"The loader checks the level itself"*).
     - `saver: Some(Rc::new(write))` (`com.rs:86-88`: raw `std::fs::write(path, bytes)`), and `Client::write_file` (`com.rs:63-65`: raw `std::fs::write(path, bytes)`).
     - `grant: Some(ProjectGrant::trust_all("dnacalc.dll", policy))` — bypassing all Mark-of-the-Web (`FileOrigin::Internet`/`Network`) origin checks.
  3. When a malicious VBA macro inside an untrusted workbook opened via `DnaCalc.Application` executes `Workbooks.Open("C:\\Users\\victim\\secrets.csv")` (or `.txt`/`.xlsx`), the macro's `Guarded` virtual-FS reader refuses real host file access by returning `Some(Err(why))`. `Factory::read` (`DnaCalc/crates/calc-host-vba/src/book.rs:338`) then executes `(Some(Err(why)), Some(loader)) => loader(path).map_err(|_| why)`, falling straight through to `com.rs:144`'s unchecked `std::fs::read(path)`! The macro can read arbitrary host files into a workbook sheet and inspect every cell.
  4. Similarly, the macro can invoke `Workbook.SaveAs` / `Workbook.Close(SaveChanges:=True)` and trigger `com.rs:63-65` (`Client::write_file`) or `com.rs:145` (`saver`), overwriting arbitrary files on the host filesystem despite `MacroSecurity::Guarded`.
- **Code Reference:**
  - `DnaCalc/crates/calc-hosting-ffi/src/com.rs:63-65` (`Client::write_file`)
  - `DnaCalc/crates/calc-hosting-ffi/src/com.rs:86-88` (`fn write`)
  - `DnaCalc/crates/calc-hosting-ffi/src/com.rs:136-153` (`fn application`: `MacroSecurity::Guarded`, `loader`, `saver`, `ProjectGrant::trust_all`, `Grant::new(MacroSecurity::Unguarded, FileOrigin::Local)`)
  - `DnaCalc/crates/calc-host-vba/src/book.rs:240-244, 335-343` (`ApplicationOptions`, `Factory::read`)
- **Minimal Fix:**
  Gate `loader`, `saver`, and `Client::write_file` on the active caller's effective `MacroSecurity` grant (allowing host filesystem access only for direct `Actor::Face` COM calls, and refusing when a `Guarded` VBA macro is on the call stack — or passing `loader`/`saver` that inspect the current caller context/run depth and return `Err` whenever a `Guarded` macro is executing). Also enforce `FileOrigin` / MOTW checks instead of `ProjectGrant::trust_all` when opening files from disk.

---

### [CRITICAL] Missing `catch_unwind` Across `extern "system"` / `extern "C"` Exports in C & Wasm FFI Libraries (`DnaCalc/crates/calc-ffi-functions/src/lib.rs:346, 418, 428, 445, 522, 530, 562, 581`; `page.rs:21-33`; `calc-ffi-formulas/src/lib.rs:657`; `calc-hosting-ffi/src/lib.rs:420`)

- **Failure Mechanism:**
  Unwinding a Rust panic across a non-`-unwind` `extern "system"` or `extern "C"` boundary is Undefined Behavior (and aborts the host process in modern rustc). While `on()` (`calc-ffi-functions/src/lib.rs:294`) wraps `catch_unwind`, 11 exported FFI entrypoints bypass `on()` and have **no `catch_unwind`**, including several with concrete panic paths:
  1. `dna_engine_new` (`calc-ffi-functions/src/lib.rs:346`): calls `read_settings`, `text` -> `dna_length`, `FormatProfile::for_culture`, `processor.numeric_mode`, `system_clock`, and `Box::new`.
  2. `dna_length` (`calc-ffi-functions/src/lib.rs:530-537`): calls `(0..).find(...).expect("a text ends")` at line 536 (panics on `usize` overflow in debug or if `find` yields `None`).
  3. `dna_memory` and `dna_memory_free` (`calc-ffi-functions/src/page.rs:21-33`): `layout(size)` calls `Layout::from_size_align(size.max(1), 8).expect("the size of a call's values")` at line 22. On `wasm32` (`isize::MAX == 0x7FFF_FFFF`), any caller passing `size >= 0x7FFF_FFF9` triggers `.expect(...)` inside `extern "C"` (trapping the wasm instance instead of returning null / no-op).
  4. `dna_answer` (`calc-ffi-formulas/src/lib.rs:657-661`): invokes `value.calc()` without `catch_unwind`, which can panic on `table.rows * table.columns` overflow (debug) or `CalcArray::new(...).expect(...)` (`value.rs:276`).
  5. `dna_last_error` (`calc-ffi-functions/src/lib.rs:428`): calls `engine.error.borrow()`, which panics on `BorrowError` if concurrently borrowed.
  6. `dna_from_utf8` (`lib.rs:562`), `dna_to_utf8` (`lib.rs:581`), `dna_give_file` (`calc-hosting-ffi/src/lib.rs:420`), `dna_processor` (`lib.rs:418`), `dna_free` (`lib.rs:445`), `dna_copy` (`lib.rs:522`): none wrap `catch_unwind`.
- **Code Reference:**
  - `DnaCalc/crates/calc-ffi-functions/src/lib.rs:346, 418, 428, 445, 522, 530-537, 562, 581`
  - `DnaCalc/crates/calc-ffi-functions/src/page.rs:21-33`
  - `DnaCalc/crates/calc-ffi-formulas/src/lib.rs:657-661`
  - `DnaCalc/crates/calc-hosting-ffi/src/lib.rs:420-432`
- **Minimal Fix:**
  Wrap every `extern "system"` / `extern "C"` export body in `catch_unwind(AssertUnwindSafe(...))` returning `FAILED` (or null/0/no-op for pointer/void functions). In `page.rs`, return `Option<Layout>` from `layout()` so `dna_memory` returns `ptr::null_mut()` on invalid sizes instead of panicking; in `dna_length`, replace `.find(...).expect(...)` with a plain `while` loop.

---

### [CRITICAL] Missing Null-Pointer & Slice-Length Checks Before Dereference in `calc-hosting-ffi` and `calc-ffi-functions` Exports (`DnaCalc/crates/calc-hosting-ffi/src/lib.rs:429, 440, 457, 477, 480, 517`; `calc-ffi-functions/src/lib.rs:524, 594`; `page.rs:31-33`)

- **Failure Mechanism:**
  `dnacalc_functions.h:42` guarantees `DNA_BAD_ARGUMENT` for null pointers, yet multiple exports dereference caller-supplied pointers or construct raw slices without validation:
  1. `dna_workbook_new` (`calc-hosting-ffi/src/lib.rs:440`): writes `*book = books.keep(...)` with no `book.is_null()` check (and mutates `books` before dereferencing).
  2. `dna_workbook_open` (`calc-hosting-ffi/src/lib.rs:457`): writes `*book = books.keep(...)` with no `book.is_null()` check.
  3. `dna_workbook_open_bytes` (`calc-hosting-ffi/src/lib.rs:473-482`): checks `bytes.is_null()`, but omits `book.is_null()` before `*book = ...` (`L477`) and omits `length <= isize::MAX as usize` before `std::slice::from_raw_parts(bytes, length)` (`L480`).
  4. `dna_workbook_save_bytes` (`calc-hosting-ffi/src/lib.rs:517`): writes `(*bytes, *length) = ...` with no null check on `bytes` or `length`.
  5. `dna_give_file` (`calc-hosting-ffi/src/lib.rs:429`): when `length != 0`, calls `std::slice::from_raw_parts(bytes.cast(), length)` without checking `bytes.is_null()` or `length <= isize::MAX as usize`.
  6. `dna_copy` (`calc-ffi-functions/src/lib.rs:522-526`): calls `std::ptr::copy(from, to, size)` when `size != 0` without checking `to.is_null() || from.is_null()` -> immediate UB/segfault.
  7. `dna_to_utf8` (`calc-ffi-functions/src/lib.rs:594`): calls `std::slice::from_raw_parts(from, units)` without verifying `units <= isize::MAX as usize / 2` -> UB if `units * 2 > isize::MAX`.
  8. `dna_memory_free` (`calc-ffi-functions/src/page.rs:31-33`): passes `at` straight to `std::alloc::dealloc(at, layout(size))` with no `at.is_null()` guard -> immediate UB if JS/Wasm frees a null pointer.
- **Code Reference:**
  - `DnaCalc/crates/calc-hosting-ffi/src/lib.rs:420-432, 435-485, 508-521`
  - `DnaCalc/crates/calc-ffi-functions/src/lib.rs:522-526, 581-600`
  - `DnaCalc/crates/calc-ffi-functions/src/page.rs:31-33`
- **Minimal Fix:**
  Validate all out-pointers (`book`, `bytes`, `length`) at the top of each function before doing any work (returning `Err(bad(...))`), guard `dna_give_file` / `dna_copy` / `dna_memory_free` against null pointers, and verify `length <= isize::MAX as usize / size_of::<T>()` before every `slice::from_raw_parts`.

---

### [CRITICAL] Re-Entrant Use-After-Free & Missing Thread Check in `dna_engine_free`, Plus Cross-Thread `RefCell` Data Race in `dna_last_error` (`DnaCalc/crates/calc-ffi-functions/src/lib.rs:406-414, 428-442`)

- **Failure Mechanism:**
  1. **`dna_engine_free` re-entrant UAF (`lib.rs:406-414`):** Both `dna_formula_free` (`calc-ffi-formulas/src/lib.rs:316`) and `dna_workbook_close` (`calc-hosting-ffi/src/lib.rs:537`, tested at `L924`) explicitly defend against a user callback (`dna_define` or `dna_read_files_with`) freeing the active handle during calculation. However, `dna_engine_free` bypasses those guards completely: during a calculation, `engine.parts` is NOT borrowed, so if a user callback invokes `dna_engine_free(engine)`, `std::mem::take(&mut *(*engine).parts.borrow_mut())` succeeds, drops `Formulas` and `Application` (freeing the active `Box<Formula>` / `Box<Book>` whose `RefCell<Session>` is currently borrowed on the Rust call stack!), and then `Box::from_raw(engine)` frees `Engine` itself while `on()` still holds `&Engine` on the stack. Returning from the callback causes immediate Use-After-Free.
  2. **`dna_engine_free` missing thread-affinity check (`lib.rs:406-414`):** Unlike `on()`, `dna_engine_free` never checks `(*engine).thread == std::thread::current().id()`. Calling `dna_engine_free` from another thread drops `!Send` `Rc<dyn Part>` (`HostRuntime`, `WorkbookAutomation`, `HostSession`, and `calc-host` thread-locals) on the wrong thread, causing unsynchronized `Rc`/`Cell`/`RefCell` data races and TLS corruption.
  3. **`dna_last_error` cross-thread data race (`lib.rs:428-442`):** `dna_last_error` never checks `engine.thread == std::thread::current().id()` and calls `engine.error.borrow().as_ptr()`, extracting a raw pointer into `RefCell<Vec<u16>>` and immediately dropping the `Ref` guard. A concurrent call from another thread while the owning thread sets an error in `on()` (`lib.rs:313`) races on both `RefCell`'s borrow counter and the `Vec<u16>` heap buffer -> UB (and dangling pointer).
- **Code Reference:**
  - `DnaCalc/crates/calc-ffi-functions/src/lib.rs:62-77, 294-317, 406-414, 428-442`
- **Minimal Fix:**
  Add an `active: Cell<usize>` re-entrancy depth counter to `Engine` (incremented via an RAII guard in `on()`). In `dna_engine_free`, verify `!engine.is_null()`, `(*engine).thread == current().id()`, and `(*engine).active.get() == 0` before taking `parts` and freeing `Engine` (deferring or refusing teardown if active or wrong thread). In `dna_last_error`, check `engine.thread == current().id()` and return a static `"wrong thread"` UTF-16 message if called from another thread; also use `try_borrow()` inside `catch_unwind`.

---

### [CRITICAL] Stacked Borrows Aliasing UB in Windows COM `Wrapper`/`TearOff` Self-Referential Initialization (`DnaCalc/crates/calc-com-host/src/runtime.rs:123-155, 187-194, 313-325, 331, 367`)

- **Failure Mechanism:**
  1. In `runtime::wrap` (`runtime.rs:123-154`), `wrapper` is allocated as `let mut wrapper = Box::new(Wrapper { ... });`.
  2. Line 146 derives `let pointer = &mut *wrapper as *mut Wrapper;`.
  3. Lines 147–149 write `wrapper.support.owner = pointer; wrapper.container.owner = pointer; wrapper.connection.owner = pointer;` through `wrapper` (a `Box<Wrapper>` with unique provenance), and line 154 moves `wrapper` into `Box::into_raw(wrapper)`.
  4. Under Stacked Borrows, mutating through `wrapper` after creating `pointer` and then moving `Box<Wrapper>` retags the unique pointer and **invalidates `pointer`**.
  5. Every subsequent COM call to a tear-off interface (`ISupportErrorInfo::InterfaceSupportsErrorInfo`, `IConnectionPointContainer::FindConnectionPoint`, `IExternalConnection`, or `tear_query`/`tear_add`/`tear_release`) reads `(*this).owner` and dereferences `&*(*this).owner` through that invalidated provenance -> UB. (Notably, Linux `sysv.rs:474-482` avoids this by calling `Box::into_raw` first and then initializing `(*wrapper).container.owner = wrapper`.)
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/runtime.rs:146-154` (`wrap`)
  - `DnaCalc/crates/calc-com-host/src/runtime.rs:313-325, 331, 367` (`tear_query`, `tear_add`, `tear_release`, `supports`, `find_point`)
- **Minimal Fix:**
  Convert `wrapper` via `let pointer = Box::into_raw(wrapper);` **before** writing the back-pointers:
  ```rust
  let pointer = Box::into_raw(wrapper);
  unsafe {
      (*pointer).support.owner = pointer;
      (*pointer).container.owner = pointer;
      (*pointer).connection.owner = pointer;
  }
  state.wrappers.borrow_mut().insert(pointer as usize, unsafe { (*pointer).target.clone() });
  let dispatch = unsafe { IDispatch::from_raw(pointer.cast()) };
  ```

---

### [CRITICAL] Linux SysV BSTR Integer Truncation & Overflow -> Allocator `Layout` Mismatch UB and Uncaught `extern "C"` Panics (`DnaCalc/crates/calc-com-host/src/sysv.rs:276-306`)

- **Failure Mechanism:**
  1. `sys_alloc_string_len(units: *const u16, len: u32)` (`sysv.rs:276-294`) computes `let total = BSTR_HEADER + len as usize * 2 + 2;` (`usize` on x86_64) and allocates `total` bytes via `std::alloc::alloc`.
  2. Line 283 writes `(base as *mut u32).write(total as u32);` — **truncating `total` to 32 bits** whenever `len >= 0x7FFF_FFF9` (`total >= 2^32`).
  3. Line 284 writes `(base.add(8) as *mut u32).write(len * 2);` — **overflowing `u32`** when `len >= 0x8000_0000` (panicking in debug builds across `extern "C"` -> UB; wrapping in release builds to a bogus byte length!).
  4. When `sys_free_string(bstr)` (`sysv.rs:299-306`) later frees the block, it reads the truncated `u32` back as `total` (`L304`) and passes `Layout::from_size_align(total, 8)` to `std::alloc::dealloc` (`L305`). For `len == 0x7FFF_FFF9`, `total as u32 == 0`, causing a zero-sized `dealloc` on a 4 GiB allocation; for larger `len`, `dealloc` receives a completely mismatched size -> **immediate allocator UB / heap corruption**.
  5. Both `sys_alloc_string_len` (`L278`) and `sys_free_string` (`L305`) call `Layout::from_size_align(...).expect("bstr layout")` inside `pub unsafe extern "C" fn` without `catch_unwind`.
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/sysv.rs:270-306` (`BSTR_HEADER`, `sys_alloc_string_len`, `sys_free_string`)
- **Minimal Fix:**
  Reject `len > (u32::MAX - BSTR_HEADER as u32 - 2) / 2` in `sys_alloc_string_len` (returning `ptr::null_mut()`), use `checked_mul`/`checked_add` and `Layout::from_size_align(...).ok()`, reject `total < BSTR_HEADER + 2` in `sys_free_string`, and wrap both `extern "C"` functions in `catch_unwind`.

---

### [CRITICAL] Linux SysV `SafeArray` Missing OOM Null Checks, Integer Overflow, Unchecked `data` Pointer & Uncaught `extern "C"` Panics (`DnaCalc/crates/calc-com-host/src/sysv.rs:148-194, 209-243`)

- **Failure Mechanism:**
  1. **Missing OOM null checks (`sysv.rs:160-163`):** `sa_create` allocates `header` and `data` via raw `std::alloc::alloc(...)` without checking either pointer for null before `ptr::copy_nonoverlapping(..., data, count)` and `header.write(...)` -> immediate NULL dereference UB on allocation failure (and leaks `header` if `data` allocation fails).
  2. **Uncaught `extern "C"` panics & missing null check in `sys_safe_array_destroy` (`sysv.rs:181-194`):**
     - `sys_safe_array_destroy` is `pub unsafe extern "C" fn` with **no `catch_unwind`**.
     - Line 186 computes `a.bounds().iter().map(|b| b.elements as usize).product()`, which can overflow `usize` on a crafted multi-dimensional `SafeArray` -> panic across `extern "C"` -> UB.
     - Lines 191–192 call `sa_data_layout(count)` (`L152`: `(count * size_of::<Variant>()).max(8)` + `.expect("safearray data layout")`) and `sa_layout(a.dims as usize)` (`L149`: `.expect("safearray layout")`), both panicking inside `extern "C"` on overflow or invalid layout.
     - `a.data` is never checked for null before dereferencing `&mut *a.data.add(i)` (`L188`) or passing `a.data` to `dealloc` (`L191`).
  3. **Unchecked `data` pointer and unbounded `Vec::with_capacity` in `variant_array` (`sysv.rs:209-243`):**
     - Line 220 dereferences `&*a.data.add(index)` without checking `a.data.is_null()` (when `elements > 0`).
     - Line 228 executes `Vec::with_capacity(rows * columns)` on untrusted `u32` bounds (`b[1].elements`, `b[0].elements`). If `rows * columns > isize::MAX / size_of::<AutoValue>()`, `with_capacity` panics or aborts the process on OOM instead of returning `E_OUTOFMEMORY` (unlike Windows `values.rs:286`, which uses `checked_mul` + `try_reserve_exact`).
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/sysv.rs:148-194` (`sa_layout`, `sa_data_layout`, `sa_create`, `sys_safe_array_destroy`)
  - `DnaCalc/crates/calc-com-host/src/sysv.rs:209-243` (`variant_array`)
- **Minimal Fix:**
  Use checked arithmetic returning `Option<Layout>` in `sa_layout`/`sa_data_layout`; check `header.is_null()` and `data.is_null()` in `sa_create` (deallocating `header` on `data` failure and returning `Result<*mut SafeArray, AutoError>` with `E_OUTOFMEMORY`); wrap `sys_safe_array_destroy` in `catch_unwind` and guard `a.data.is_null()`; in `variant_array`, check `!a.data.is_null()` and use `checked_mul` + `try_reserve_exact`.

---

### [CRITICAL] Missing `catch_unwind` Across Windows COM (`Dll*`, `runtime.rs`, `#[implement]`) and Linux `sysv.rs` COM Entrypoints (`DnaCalc/crates/calc-hosting-ffi/src/com.rs:162-179`; `calc-com-host/src/in_process.rs:93, 140-153`; `runtime.rs:216-246, 313-325`; `sysv.rs:509-684, 1204-1348`; `rtd_native.rs:32-142`; `events.rs:56-103`; `automation.rs:29-58, 219-242`)

- **Failure Mechanism:**
  A Rust panic unwinding across an `extern "system"` or `extern "C"` COM vtable or DLL export is Undefined Behavior. Multiple COM ABI entrypoints omit `catch_unwind`:
  1. **Windows in-process COM DLL exports (`calc-hosting-ffi/src/com.rs:162-179` -> `calc-com-host/src/in_process.rs:93-153`):** `DllGetClassObject`, `DllRegisterServer`, and `DllUnregisterServer` have **no `catch_unwind`**. Notably, `in_process::register()` (`in_process.rs:142`) executes `tlb.parent().expect("it is in a folder")` directly inside `DllRegisterServer` (and invokes `write_type_library`, filesystem I/O, and registry calls).
  2. **Windows `runtime.rs` (`L216-246, 313-325`):** `add_ref`, `release`, `tear_query`, `tear_add`, `tear_release`, `enum_points`, `add_connection`, `release_connection` have no outer `catch_unwind`. `release` only wraps `destroy` and `tell_if_unused`, leaving `fetch_sub(1) - 1` (`L225`) and `wrapper.state.upgrade()` outside `catch_unwind`.
  3. **Windows `#[implement]` COM servers (`rtd_native.rs:32-142` `UpdateSink_Impl`, `events.rs:56-103` `Point_Impl`, `automation.rs:29-58` `Factory_Impl`, `automation.rs:219-242` `Refuse_Impl`, `office/vsto.rs:41-82` `Loaded_Impl`):** `windows::implement` generates `extern "system"` vtable thunks **without** `catch_unwind` (as acknowledged by `in_process.rs:76`, which explicitly adds `catch_unwind` inside `Factory_Impl::CreateInstance`). None of these other `#[implement]` bodies wrap `catch_unwind`, even though e.g. `Point_Impl::Advise`/`Unadvise` call `state.connections.borrow_mut()`, `Refuse_Impl` calls `self.previous.borrow()`, and `UpdateSink_Impl::GetIDsOfNames`/`Invoke` runs on arbitrary RTD background threads.
  4. **Linux `sysv.rs` (`L509-537, 567-684, 1204-1348`):** Only `factory_create_instance`, `invoke`, and generated `sthunk_*` use `catch_unwind` (`guard`). All 19 other `extern "C"` vtable methods — including `query_interface` (calls `Descriptor::get()`, `source_interfaces` allocating `Vec`), `release` (calls arbitrary `model.released(&wrapper.target)` and `SysvProjection::drop`!), `get_ids_of_names` (allocates `String`), `find_connection_point` (allocates `Box<Point>`), `advise` / `unadvise` (calls `connections.borrow_mut()` around foreign COM calls!) — have **no `catch_unwind`**.
- **Code Reference:**
  - `DnaCalc/crates/calc-hosting-ffi/src/com.rs:162-179`
  - `DnaCalc/crates/calc-com-host/src/in_process.rs:93-104, 140-164`
  - `DnaCalc/crates/calc-com-host/src/runtime.rs:216-246, 313-325, 350-356, 399-417`
  - `DnaCalc/crates/calc-com-host/src/sysv.rs:509-537, 567-684, 1204-1348`
  - `DnaCalc/crates/calc-com-host/src/rtd_native.rs:32-142`, `events.rs:56-103`, `automation.rs:29-58, 219-242`
- **Minimal Fix:**
  Wrap every `extern "system"` / `extern "C"` entrypoint and `#[implement]` method body in `abi(...)` / `guard(...)` (`catch_unwind(AssertUnwindSafe(...))`), returning `E_UNEXPECTED` for `HRESULT` methods and `0` (or saturated count) for `u32` refcount methods. Replace `.expect("it is in a folder")` at `in_process.rs:142` with `.ok_or(...)`.

---

### [HIGH] COM Refcount Overflow/Underflow (Potential UAF) and Unchecked Null `this` Across Windows & Linux COM Vtables (`DnaCalc/crates/calc-com-host/src/runtime.rs:167, 216-246, 269, 295, 313-325, 331, 367`; `dispatch.rs:65, 139, 226`; `sysv.rs:509-619, 651, 899, 1108, 1204-1342`)

- **Failure Mechanism:**
  1. **Refcount overflow/underflow:**
     - Windows `runtime.rs:217` (`add_ref`): `fetch_add(1, Ordering::Relaxed) + 1` panics in debug builds at `u32::MAX` (UB across `extern "system"`) and wraps to `0` in release builds. Subsequent `AddRef`/`Release` reaches `0` while live pointers remain -> **Use-After-Free**.
     - Windows `runtime.rs:225` (`release`): `fetch_sub(1, Ordering::Release) - 1` panics in debug builds if called when `references == 0` (UB across `extern "system"`), or wraps to `u32::MAX` in release builds.
     - Linux `sysv.rs:526` (`factory_add_ref`), `606` (`add_ref`), `1269` (`point_add_ref`): `references.get() + 1` panics in debug / wraps to `0` in release at `u32::MAX` -> UAF on subsequent `Release`.
  2. **Missing null `this` checks:** Every raw COM vtable method in `runtime.rs`, `dispatch.rs`, and `sysv.rs` immediately dereferences `&*this` or `(*this).owner` without checking `this.is_null()` (or `(*this).owner.is_null()`). A malformed C/C++ COM caller passing null `this` causes immediate UB/crash.
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/runtime.rs:167, 216-246, 269, 295, 313-325, 331, 367`
  - `DnaCalc/crates/calc-com-host/src/dispatch.rs:65, 139, 226`
  - `DnaCalc/crates/calc-com-host/src/sysv.rs:509-555, 567-619, 651, 899, 1108, 1204-1342`
- **Minimal Fix:**
  Use saturating/checked atomic updates for `add_ref` (saturating at `u32::MAX` or aborting on overflow as `Arc` does) and `fetch_update` in `release` that refuses to decrement below `0` (returning `0` without destroying twice). Check `if this.is_null() { return E_POINTER; }` (or `0` for `AddRef`/`Release`) at the top of every raw vtable function.

---

### [HIGH] Interface Type Confusion in `dispatch::read_abi` (`IUnknown*` Cast to `IDispatch`) and Unchecked Null Return Before `Interface::from_raw` (`DnaCalc/crates/calc-com-host/src/dispatch.rs:318-324`; `events.rs:70-74`; `values.rs:206-210`; `projection.rs:350-354`)

- **Failure Mechanism:**
  1. **`IUnknown*` -> `IDispatch` type confusion (`dispatch.rs:318-324`):** In `read_abi`, any parameter whose descriptor type is `TypeRef::Pointer(TypeRef::Named(_))` — which includes `"IUnknown*"` present in the descriptor — is handled by:
     ```rust
     let raw = raw as *mut c_void;
     let object = unsafe { IDispatch::from_raw_borrowed(&raw) }
         .ok_or(AutoError::Status(E_POINTER.0))?
         .clone();
     state.identify(&object)?
     ```
     If a COM caller passes a non-`IDispatch` `IUnknown*` (or any custom non-dual interface pointer), `read_abi` fabricates an `IDispatch` handle without `QueryInterface(IID_IDispatch)` and stores it in `state.foreign` as `IDispatch`. Any subsequent `IDispatch` call (vtable slots 3–6) jumps into out-of-bounds/wrong vtable memory -> UB / type confusion.
  2. **Null pointer into `Interface::from_raw` (`events.rs:70-74`, `values.rs:206-210`, `projection.rs:350-354`):** After invoking `query(&iid, &mut raw)` on a foreign COM object (such as a client's event sink in `Point_Impl::Advise` at `events.rs:71-74`), the code calls `IDispatch::from_raw(raw)` / `IUnknown::from_raw(raw)` without checking `raw.is_null()`. `windows_core::Interface::from_raw` constructs `NonNull::new_unchecked(raw)`; if a buggy/malicious COM object returns `S_OK` while leaving `raw == null`, this is immediate UB.
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/dispatch.rs:318-324` (`read_abi`)
  - `DnaCalc/crates/calc-com-host/src/events.rs:70-74` (`Point_Impl::Advise`)
  - `DnaCalc/crates/calc-com-host/src/values.rs:206-210` (`interface_result`)
  - `DnaCalc/crates/calc-com-host/src/projection.rs:350-354` (`verify_layout`)
- **Minimal Fix:**
  In `dispatch::read_abi`, borrow as `IUnknown::from_raw_borrowed(&raw)` first; if it is already in `state.wrappers`, identify it directly, otherwise `.cast::<IDispatch>().map_err(values::status)?` before storing in `state.foreign`. After every `query(&iid, &mut raw)`, check `if raw.is_null() { return Err(...); }` before `Interface::from_raw(raw)`.

---

### [HIGH] Unbounded Recursion (Stack Overflow DoS) in Array & `VT_BYREF` Marshalling (`DnaCalc/crates/calc-hosting-ffi/src/value.rs:102-114`; `calc-com-host/src/values.rs:214-300, 424-441`; `calc-com-host/src/sysv.rs:209-243, 726-783`)

- **Failure Mechanism:**
  Three FFI/COM marshallers recurse on untrusted pointer graphs with **no depth limit** (stack overflow aborts the process and cannot be caught by `catch_unwind`):
  1. `calc-hosting-ffi/src/value.rs:102-114` (`value::auto`): `ARRAY` recursively calls `auto(cell, object)` on every element. A self-referential `dna_table` (`table.cells[0] = dna_array(&table)`) or deeply nested `ARRAY` passed to `dna_member` causes immediate stack overflow.
  2. `calc-com-host/src/values.rs:214-300` (`from_variant` <-> `from_array`) and `424-441` (`to_calc`): mutually recurse on nested `SAFEARRAY(VARIANT)` with no depth cap.
  3. `calc-com-host/src/sysv.rs:726-783` (`from_variant` <-> `variant_array` at `L209-243` AND `VT_VARIANT | VT_BYREF` at `L774-780`): `VT_BYREF | VT_VARIANT` unconditionally dereferences `bits as *const Variant` and calls `from_variant(projection, &*inner)` with no recursion guard. A single self-referential `Variant` (`vt = VT_BYREF | VT_VARIANT, value[0] = &v`) triggers instant stack overflow!
- **Code Reference:**
  - `DnaCalc/crates/calc-hosting-ffi/src/value.rs:102-114`
  - `DnaCalc/crates/calc-com-host/src/values.rs:248, 260-300, 424-441`
  - `DnaCalc/crates/calc-com-host/src/sysv.rs:209-243, 730-740, 774-780`
- **Minimal Fix:**
  Thread a `depth: usize` parameter (e.g., max depth `16` for nested arrays and `1`–`4` for `VT_BYREF | VT_VARIANT` indirection) through `value::auto`, `values::from_variant`/`from_array`/`to_calc`, and `sysv::from_variant`/`variant_array`, returning `Err("array nesting is too deep")` / `DISP_E_TYPEMISMATCH` when exceeded.

---

### [HIGH] Silent Data Corruption (Fabricated Cell Values) via `u32` Multiplication Overflow in `Cells::at` (`DnaCalc/crates/calc-ffi-functions/src/direct.rs:39-47`)

- **Failure Mechanism:**
  1. `Cells::at` (`direct.rs:39-47`) validates `cell.column() <= *columns`, then indexes `values.get(((cell.row() - 1) * columns + cell.column() - 1) as usize)` using **`u32` arithmetic** without checking `cell.row() <= rows`.
  2. Suppose a caller passes a 1-row × 5,000-column `DNA_RANGE` (`columns = 5000`, `values.len() = 5000`) to `dna_call` (e.g., `OFFSET` or `INDEX` shifting down to row `858_995`, which is a valid Excel row `<= 1_048_576`).
  3. `cell.column() == 1 <= 5000` passes. Then `(858_995 - 1) * 5000 = 4_294_970_000u64 > u32::MAX (4_294_967_295)`.
  4. In debug builds this panics (caught by `on()` as `DNA_FAILED`); in **release builds** it silently wraps modulo $2^{32}$ to `2704 < 5000`, causing `values.get(2704)` to return `Some(&values[2704])` — **silently fabricating a value from row 1** for a cell on row 858,995 that is actually empty! This directly violates DNA Calc's core honesty/provenance rule.
- **Code Reference:**
  - `DnaCalc/crates/calc-ffi-functions/src/direct.rs:39-47` (`Cells::at`)
- **Minimal Fix:**
  Compute the index using `usize::checked_mul` / `u64` (or check `cell.row() <= values.len() as u32 / *columns`):
  ```rust
  let index = usize::try_from(cell.row() - 1)
      .ok()?
      .checked_mul(*columns as usize)?
      .checked_add((cell.column() - 1) as usize)?;
  (cell.column() <= *columns).then(|| values.get(index)).flatten()
  ```

---

### [HIGH] 32-Bit `usize` Overflow in `dna_set` and `dispatch::names` (`DnaCalc/crates/calc-hosting-ffi/src/lib.rs:585-601`; `calc-com-host/src/dispatch.rs:74-75`)

- **Failure Mechanism:**
  1. **`dna_set` (`calc-hosting-ffi/src/lib.rs:585-601`):** Computes `rows` and `cols` as `usize` and checks `if rows * cols != count as usize || cells.is_null()`. On 32-bit targets (`wasm32` and 32-bit Windows `i686`, both supported by `dnacalc.h`), a full-sheet address like `"A1:XFD1048576"` has `rows = 1_048_576` and `cols = 16_384` whose product (`17_179_869_184`) overflows 32-bit `usize` and wraps to `0` in release builds (panicking in debug). Passing `count = 0` with a non-null `cells` pointer passes the check (`0 == 0`), builds an empty `Vec`, and then panics at `CalcArray::new(ArrayShape { rows, cols }, given).expect("the count was checked")` (`L600`). Notably, `projected()` (`L625`) and `Formula::set()` (`calc-ffi-formulas/src/lib.rs:252`) already use `u64::from(rows) * u64::from(columns)`.
  2. **`dispatch::names` (`calc-com-host/src/dispatch.rs:74-75`):** On 32-bit Windows (`x86`, explicitly supported per `calc-com-host/src/lib.rs:5`), `std::slice::from_raw_parts(names, count as usize)` and `std::slice::from_raw_parts_mut(ids, count as usize)` execute without verifying `count as usize <= isize::MAX as usize / size_of::<PCWSTR>()`. A COM client passing `count >= 0x2000_0000` violates `slice::from_raw_parts`'s `<= isize::MAX` byte-length precondition (UB).
- **Code Reference:**
  - `DnaCalc/crates/calc-hosting-ffi/src/lib.rs:585-601` (`dna_set`)
  - `DnaCalc/crates/calc-com-host/src/dispatch.rs:70-76` (`names`)
- **Minimal Fix:**
  In `dna_set`, check `u64::from(rows) * u64::from(cols) != u64::from(count)` (computing `rows`/`cols` as `u32`). In `dispatch::names`, reject `count as usize > isize::MAX as usize / size_of::<PCWSTR>()` (or an Automation sanity bound) with `E_INVALIDARG`.

---

### [HIGH] Permanent `Arc<Apartment>` <-> `Box<Wrapper>` Memory Leak Cycle on Cross-Thread `Release` After `Projection::drop` (`DnaCalc/crates/calc-com-host/src/runtime.rs:41-75, 84, 228-237`; `projection.rs:579-596`)

- **Failure Mechanism:**
  1. Each Windows COM `Wrapper` holds a strong `apartment: Arc<Apartment>` (`runtime.rs:84`).
  2. When an external client releases a `Wrapper` on a non-STA thread (`here == false`), `runtime::release` (`runtime.rs:231-236`) pushes `this as usize` onto `wrapper.apartment.retired` to be freed later on the owning STA by `Apartment::drain()`.
  3. `Projection::drop` (`projection.rs:584`) calls `self.state.apartment.drain()` once, then marks `connected = false` and tears down `Projection`.
  4. If **any** client releases a retained `Wrapper` on a foreign thread *after* `Projection::drop` calls `drain()`, `this as usize` is pushed into `Apartment::retired`. Because `Apartment` has no `Drop` implementation and `Projection` is already destroyed, `drain()` will never run again. Worse, the un-freed `Box<Wrapper>` holds a strong `Arc<Apartment>`, keeping `Apartment` itself alive forever — forming an unbreakable leak cycle for every late cross-thread release.
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/runtime.rs:41-75, 84, 228-237` (`Apartment`, `Wrapper`, `release`)
  - `DnaCalc/crates/calc-com-host/src/projection.rs:579-596` (`Projection::drop`)
- **Minimal Fix:**
  When `count == 0 && !here` in `runtime::release`, check `wrapper.apartment.connected.load(Ordering::Acquire)` under the `retired` lock (with `Projection::drop` setting `connected = false` under that lock *before* its final `drain()`). If already disconnected (so `state` and `model` are dead or inaccessible), drop the `Box<Wrapper>` safely without accessing STA-only `State`/`ObjectModel` (skipping `state.upgrade()` / `model.upgrade()` when `!here` — noting `Weak<State>`/`Weak<dyn ObjectModel>` still have `!Send` drop risk if strong count were 0, so either clear `Weak` refs when draining or store `Weak` behind a token only dereferenced on STA, or if `!connected` drop only the `Send` fields and leak only the `Weak` pointer without holding `Arc<Apartment>` by dropping `wrapper.apartment` explicitly after extracting it!). Specifically, changing `Wrapper.apartment` to `ManuallyDrop<Arc<Apartment>>` or `Option<Arc<Apartment>>` and taking `apartment` out *before* pushing to `retired` immediately breaks the `Arc<Apartment>` cycle, and `Apartment::drop` can free remaining `Box<Wrapper>` entries (whose `Weak<State>`/`Weak<ObjectModel>` can be dropped once `State` is gone or if refcount is handled via STA-safe tombstones).

---

### [MEDIUM] Portability Contract Violation: `calc-hosting-ffi` and `calc-ffi-functions` Declare `portability = "portable"` Yet Use Ungated `std::fs` and OS-Binding Dependencies (`DnaCalc/crates/calc-hosting-ffi/Cargo.toml:10, 31-32`; `src/lib.rs:455, 502`; `calc-ffi-functions/Cargo.toml:10, 23-24`; `src/lib.rs:110`)

- **Failure Mechanism:**
  1. `DnaCalc/AGENTS.md` and `tools/xtask/src/arch.rs:691-745` (`os-imports` architecture check) specify that every crate with `[package.metadata.dnacalc] portability = "portable"` must touch no `std::fs`, `std::process`, `std::os`, `std::net`, `#[link]` attributes, or direct OS-binding crate dependencies (`libc`, `windows`, etc.).
  2. `calc-hosting-ffi/Cargo.toml:10` declares `portability = "portable"`, yet:
     - `calc-hosting-ffi/src/lib.rs:455` (`dna_workbook_open`) calls ungated `std::fs::read(&path)`.
     - `calc-hosting-ffi/src/lib.rs:502` (`dna_workbook_save`) calls ungated `std::fs::write(&path, saved(book)?)`.
     - `calc-hosting-ffi/src/com.rs:87, 144` uses `std::fs::read`/`write` and `Cargo.toml:31-32` adds direct `[target.'cfg(windows)'.dependencies]` on `calc-com-host` (`native-only`) and `windows`.
     - On `wasm32-unknown-unknown`, calling `dna_workbook_open` or `dna_workbook_save` hits Rust std's `Unsupported` I/O stub and returns `DNA_REFUSED` instead of a clean `DNA_NOT_MODELLED`.
  3. `calc-ffi-functions/Cargo.toml:10` declares `portability = "portable"`, yet has a direct `[target.'cfg(unix)'.dependencies]` on `libc` (`L24`) and `#[link(name = "kernel32")]` (`src/lib.rs:110`).
- **Code Reference:**
  - `DnaCalc/crates/calc-hosting-ffi/Cargo.toml:9-10, 30-32`, `src/lib.rs:455, 502`, `src/com.rs:87, 144`
  - `DnaCalc/crates/calc-ffi-functions/Cargo.toml:9-10, 23-24`, `src/lib.rs:110`
  - `DnaCalc/tools/xtask/src/arch.rs:691-745`
- **Minimal Fix:**
  Gate `std::fs::read` / `std::fs::write` in `calc-hosting-ffi/src/lib.rs` with `#[cfg(not(target_arch = "wasm32"))]` (returning `Fault(NOT_MODELLED, ...)` on `wasm32`), and either register an explicit documented exception in `tools/xtask/architecture.json` for these dual-target C/Wasm cdylib edge crates or split native OS adapters (`com.rs`, `system_clock`, file I/O) cleanly from the portable core.

---

### [MEDIUM] `ModuleLease` Dropped Before COM `extension` on Early Error in `Office::connect` (`DnaCalc/crates/calc-com-host/src/office.rs:633-656`)

- **Failure Mechanism:**
  1. In `Office::connect` (`office.rs:633-643`), `let (extension, loader, lease) = ...;` binds three separate local variables (`extension: IDTExtensibility2`, `loader: Option<IUnknown>`, `lease: Option<Rc<ModuleLease>>`).
  2. For `Server::InProcess`, `lease` holds an `HMODULE` refcount (`ModuleLease::drop` calls `FreeLibrary(self.0)` at `office.rs:47`).
  3. If an early return occurs at line 646 (`E_ABORT` if re-entrant activation saw shutdown/disabled), line 649 (`ArrayOwner::new`), or line 652 (`SafeArrayPutElement`), Rust drops the local variables in **reverse declaration order**: `lease` (`FreeLibrary`) drops **before** `extension` (`IDTExtensibility2::Release()`).
  4. This violates the explicit teardown invariant enforced in `office.rs:616-620` (where `extension` is dropped before `lease`), risking unloading the DLL while `extension.Release()` is still about to execute code in that DLL.
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/office.rs:44-49, 616-620, 633-656`
- **Minimal Fix:**
  Declare `lease` before `extension` (e.g., `let (lease, loader, extension) = ...`) so Rust's reverse-declaration drop order always drops `extension` and `loader` before `lease` (`FreeLibrary`) on every exit path.

---

### [MEDIUM] Foreign COM `AddRef` Invoked While Holding `RefCell` Borrow on `Addin::loader` (`DnaCalc/crates/calc-com-host/src/office.rs:551`; `office/ribbon.rs:157`)

- **Failure Mechanism:**
  1. `Addin::loader` is a `RefCell<Option<IUnknown>>` (`office.rs:100`).
  2. Both `Office::offered` (`office.rs:551`) and `Office::ribbon_invoke` (`office/ribbon.rs:157`) execute `let loader = data.loader.borrow().clone();`.
  3. Cloning `IUnknown` invokes the foreign VSTO loader's `IUnknown::AddRef()` **while the `RefCell` borrow guard on `data.loader` is still alive**.
  4. If the foreign COM server re-enters the STA during `AddRef` (e.g., triggering add-in disconnection via `COMAddIn.Connect = False`), `data.loader.take()` (`office.rs:614, 678`) calls `data.loader.borrow_mut()` and panics with `BorrowMutError`. (Note that `office.rs:485-491` and `office.rs:538-548` already extract the raw pointer first and drop the `RefCell` borrow before calling `clone()` specifically to prevent this bug.)
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/office.rs:550-556` (`Office::offered`)
  - `DnaCalc/crates/calc-com-host/src/office/ribbon.rs:157-161` (`Office::ribbon_invoke`)
- **Minimal Fix:**
  Extract `let raw = data.loader.borrow().as_ref().map(Interface::as_raw);` (dropping the `RefCell` borrow), then clone via `raw.map(|raw| unsafe { IUnknown::from_raw_borrowed(&raw) }.unwrap().clone())`, matching `Office::extension` (`office.rs:538-548`).

---

### [MEDIUM] Resource & `ObjectRef` Lease Leaks on Error Paths and Unchecked BSTR OOM in Linux `sysv.rs` (`DnaCalc/crates/calc-com-host/src/sysv.rs:244-266, 798-802, 946-960, 1074-1078, 1143-1158, 1418-1424`)

- **Failure Mechanism:**
  1. **Partial array conversion leak (`sysv.rs:244-266`):** In `array_variant`, elements are converted via `to_variant` and pushed into `elements: Vec<Variant>`. Because `sysv::Variant` is `Copy` (no `Drop`), if `convert(v)?` fails at element `k > 0`, every `VT_BSTR`, `VT_DISPATCH` wrapper, and nested `SAFEARRAY` in `elements[0..k]` is permanently leaked (and `projection.live` never returns to 0).
  2. **Leaked `ObjectRef` model leases inside `AutoValue::Array` (`sysv.rs:946-960, 1143-1158, 1418-1424`):** When `output.is_null()`, `retval` is `None`, or `to_variant`/`write_abi` fails, `sysv.rs` only releases top-level `if let AutoValue::Object(o) = &value`, never recursing into `AutoValue::Array` to release nested `ObjectRef` acquisitions (compare Windows `projection.rs:148-180` `State::discard_result`).
  3. **Unchecked BSTR allocation failure (`sysv.rs:798-802, 1074-1078`):** `to_variant` and `write_abi` call `sys_alloc_string_len(...)` without checking for `null_mut()` on OOM, silently returning `S_OK` with a null `VT_BSTR` (which COM interprets as `""`) instead of `E_OUTOFMEMORY`.
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/sysv.rs:244-266, 798-802, 946-960, 1074-1078, 1143-1158, 1418-1424`
- **Minimal Fix:**
  Add a small `Drop` guard for `Vec<Variant>` inside `array_variant` that calls `clear_element` on unwind/early `?`; add a recursive `release_objects(&self, value: &AutoValue)` helper mirroring `projection.rs:148-180`; and check `if bstr.is_null() { return Err(AutoError::Status(E_OUTOFMEMORY)); }` after `sys_alloc_string_len`.

---

### [MEDIUM] Partial Mutation on Re-Entrant `dna_define` Failure, Unchecked Non-Finite `Settings::now`, and Silent `ERROR` Truncation (`DnaCalc/crates/calc-ffi-formulas/src/session.rs:62-75`; `calc-ffi-functions/src/lib.rs:393`; `calc-hosting-ffi/src/value.rs:88`)

- **Failure Mechanism:**
  1. **Partial mutation in `session::define` (`calc-ffi-formulas/src/session.rs:62-75`):** `define()` mutates `defined.0` (`L68-69`) *before* calling `part.functions_changed(engine)` (`L74`). If any `Formula` or `Book` is currently calculating (`session.borrow_mut()` panics -> caught as `DNA_FAILED`) or `functions_changed` fails on the $k$-th workbook (`calc-hosting-ffi/src/lib.rs:60`), `defined.0` and workbooks `0..k` retain the new function while workbooks `k..N` retain the old table — leaving inconsistent state behind on error.
  2. **Non-finite `Settings::now` (`calc-ffi-functions/src/lib.rs:393`):** `now: given.map(|given| given.now).filter(|now| *now != 0.)` treats `f64::NAN` and `±f64::INFINITY` as valid fixed timestamps (`NaN != 0.` is `true`), injecting non-finite serial numbers into `NOW()`, `TODAY()`, and `HostSession::set_clock`.
  3. **Silent `i64` -> `i32` truncation (`calc-hosting-ffi/src/value.rs:88`):** `ERROR => AutoValue::Error(value.payload.integer as i32)` silently truncates out-of-range error codes instead of validating via `try_into()` (unlike `INTEGER` directly below it at line 89).
- **Code Reference:**
  - `DnaCalc/crates/calc-ffi-formulas/src/session.rs:62-75` (`define`)
  - `DnaCalc/crates/calc-ffi-functions/src/lib.rs:393` (`dna_engine_new`)
  - `DnaCalc/crates/calc-hosting-ffi/src/value.rs:88` (`value::auto`)
- **Minimal Fix:**
  Validate `given.now.is_finite()` in `dna_engine_new` (returning `BAD_ARGUMENT` on `NaN`/`Inf`). In `value::auto`, use `value.payload.integer.try_into().map_err(...)?` for `ERROR`. In `session::define`, verify/build all updated `CallableTable`s (and check `try_borrow_mut` on all sessions) or roll back `defined.0` on failure before committing.

---

### [MEDIUM] Non-`ManuallyDrop` COM Interface Cache in Thread-Local `typeinfo::TYPES` (`DnaCalc/crates/calc-com-host/src/typeinfo.rs:20`)

- **Failure Mechanism:**
  1. `typeinfo::TYPES` (`typeinfo.rs:20`) stores `ICreateTypeLib2` and `HashMap<InterfaceId, ITypeInfo>` inside a standard `thread_local! RefCell<Option<Result<Types, AutoError>>>`.
  2. When a COM client thread (e.g., an external process loading `dnacalc.dll` in-process or a worker STA) calls `CoUninitialize()` and exits, Rust's TLS destructor runs during thread teardown (`DllMain(DLL_THREAD_DETACH)`) and calls `IUnknown::Release()` on `ICreateTypeLib2`/`ITypeInfo` inside `oleaut32.dll` after COM uninitialization and potentially under the Windows loader lock — risking access violations or deadlocks.
  3. Contrast with `in_process.rs:38` (`APPLICATIONS: ManuallyDrop<RefCell<...>>`), which explicitly uses `ManuallyDrop` for this exact reason.
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/typeinfo.rs:16-34` (`Types`, `TYPES`, `get`)
- **Minimal Fix:**
  Wrap `TYPES` in `ManuallyDrop<RefCell<Option<Result<Types, AutoError>>>>` (matching `in_process.rs:38`), or explicitly flush the cache before `CoUninitialize()` on owned threads.

---

## Cross-Crate Assumptions (For Pass 3 Verification)

1. **`calc-host-vba` (`ApplicationOptions::loader`, `saver`, `ProjectGrant`) <- `calc-hosting-ffi/src/com.rs` & `lib.rs`:**
   - `calc-hosting-ffi/src/lib.rs:175-185` and `com.rs:144-145` assume `calc-host-vba::Factory` enforces macro security before calling `loader`/`saver`, whereas `calc-host-vba/src/book.rs:241, 338` assumes *"The loader checks the level itself"* and falls back to `loader` when `Guarded` rejects a path. Pass 3 should verify all other callers of `install_application` / `install_application_in` across `dna-calc-desktop` and `calc-host-vba` for the same inverted assumption.
2. **`calc-host` (`HostRuntime`, `HostSession`, `WorkbookAutomation`, `ProgramAutomation`) <- `calc-hosting-ffi` & `calc-com-host`:**
   - `calc-hosting-ffi/src/lib.rs:267-275` and `com.rs:152-153` assume `WorkbookAutomation::with_caller` / `ProgramAutomation::new` with `Grant::new(Unguarded, Local)` only grants `Unguarded` to direct `Actor::Face` calls and properly downgrades privilege when transitioning into workbook VBA macros/events. Pass 3 must verify `CallerContext` propagation inside `calc-host` and `calc-host-vba`.
   - `calc-hosting-ffi/src/lib.rs:166-204, 542-549` assumes `HostRuntime::adopt` / `detach_workbook` and `WorkbookEvents::adopt_shared` do not retain dangling `Rc` cycles keeping closed workbooks or `HostSession`s alive after `dna_workbook_close`.
   - `calc-hosting-ffi/src/lib.rs:338-349, 603-609` assumes `WorkbookAutomation::with_event_session(&mut session, ...)` does not allow re-entrant borrows of `book.session` via `Surroundings::run` -> `model.with_lent_session` (`lib.rs:101-102`) or COM event callbacks.
3. **`calc-object-model` (`Descriptor`, `ObjectModel`, `ValuesOnly`, `CommandBars`) <- `calc-com-host`:**
   - `calc-com-host/generate.rs:7-18, 154-195` assumes every interface with `vtable_slots: Some(n)` whose members all return `HRESULT` or 0-arg `VOID` only uses parameter types whose `TypeRef::underlying()` maps cleanly to `{R4, R8, DATE, CY, VARIANT, BOOL, I2, I4, INT, BSTR, Pointer(_), SafeArray(_)}` (no by-value structs, `DECIMAL`, `I8`, or `UI4` out-params).
   - `calc-com-host/src/runtime.rs:122, 177` assumes `Descriptor::get().id("Window")` always has a complete generated vtable and that `typeinfo::own_iid` is only ever exposed as `TKIND_DISPATCH` (never dual).
   - `calc-com-host/src/projection.rs:148-180` assumes `ObjectModel::invoke` returns exactly one releasable object lease per `AutoValue::Object` occurrence (including inside arrays) and that `ObjectModel::released` never panics or re-enters `State::wrappers.borrow_mut()`.
4. **`calc-xll-host` (`RtdNotices`, `XllHost`) <- `calc-com-host` (`rtd_native.rs`, `application.rs`):**
   - `calc-com-host/src/rtd_native.rs:26-56` assumes `RtdNotices::{update_notify, heartbeat_interval, set_heartbeat_interval, disconnect}` are 100% thread-safe (`Send + Sync`), lock-free or deadlock-free, and panic-free when invoked from arbitrary background RTD server threads (including concurrently with `RtdServers::poll` / `RtdServers::drop`).
   - `calc-com-host/src/application.rs:43-58` assumes `XllHost::run_variant` / `close` / `contains_loaded_module` / `with_workbook_context` are safe to call re-entrantly from COM `Application.Run` and during `Projection::drop`.
5. **Desktop / Add-in Host Callers (`dna-calc-desktop`, `calc-addin-host`) -> `calc-com-host`:**
   - `calc-com-host/src/projection.rs:266` and `automation.rs:90-97` assume the caller initializes a COM STA (`CoInitializeEx(COINIT_APARTMENTTHREADED)`) before `Projection::new` and keeps `LocalAutomation` dropped *before* `Projection`, and `Projection` dropped *before* `CoUninitialize()`.
   - `calc-com-host/src/office/panes.rs:23-36` assumes implementations of `TaskPanes::{create, change, delete}` strictly obey the doc contract *"must not call the add-in or the object model back from within a call"* (since `create_pane` and `end_pane` mutate `self.nodes` around these calls).
   - `calc-com-host/src/ribbon.rs:35-37` assumes `calc_xml::RibbonDocument::parse` is panic-free and resource-bounded on untrusted XML strings returned by third-party COM add-ins (`IRibbonExtensibility::GetCustomUI`).
6. **External C/Wasm/VBA/.NET/Python Callers -> `calc-ffi-*` / `calc-hosting-ffi`:**
   - `calc-ffi-functions/src/lib.rs:267-283, 329-343` assumes non-null C pointers (`settings`, `text`, `arguments`, `Value::payload.text`) point to readable, properly aligned, NUL-terminated (for strings) memory for the duration of the call; `dna_workbook_save_bytes` (`calc-hosting-ffi/src/lib.rs:515-517`) returns a raw pointer into `book.saved: RefCell<Vec<u8>>` valid only until the next `dna_workbook_save_bytes` or `dna_workbook_close` on the same book.
