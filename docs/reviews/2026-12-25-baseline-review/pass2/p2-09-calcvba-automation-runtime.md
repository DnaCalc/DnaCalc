# Pass 2 Deep Correctness & Systems Audit — Slice P2-09: CalcVBA Automation Carriers & Object Runtime

**Scope Audited:**
- `CalcVBA/crates/calcvba-automation/src/`: `safe_array.rs`, `variant.rs`, `bstr.rs`, `vba_record.rs`, `automation_record.rs`, `com_record.rs`, `oleaut.rs`, `object_ref.rs`, `abi.rs`, `com.rs`, `value_types.rs`, `live_counters.rs`
- `CalcVBA/crates/calcvba-runtime/src/`: `object_ref.rs`, `object_owner.rs`, `class_dispatch.rs`, `class_dispatch/{slot_thunks,implements,connection_point,type_info,error_info}.rs`, `events.rs`, `callback_thunks.rs`, `callback_thunks/linux.rs`, `pointer_helpers.rs`

**Severity Summary:** **6 CRITICAL**, **8 HIGH**, **3 MEDIUM**, **3 LOW** (20 verified findings)

---

## Findings

### CRITICAL

#### 1. **[CRITICAL] Foreign-Thread Final `Release` After Owner Expiry Drops `!Send` `Rc`/`Weak` and STA COM State Off-Thread (`SafeArray: Send/Sync` Soundness Refutation)** (`CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1559-1575`, `CalcVBA/crates/calcvba-automation/src/safe_array.rs:278-293`)
- **Failure Mechanism:**
  1. `SafeArray` declares `unsafe impl Send for SafeArray {}` and `unsafe impl Sync for SafeArray {}` (`safe_array.rs:287, 293`) under an explicit `SAFETY: ASSUMPTION` (`safe_array.rs:278-286`) asserting that `VT_DISPATCH`/`VT_UNKNOWN` elements must never be dropped off the owning VBA thread.
  2. While `object_owner.rs` introduced `OwnerTerminationChannel` to route foreign-thread final releases back to the owning VBA thread, `compat_release` (`object_ref.rs:1559-1575`) only queues to `pending_drops` when `channel.as_ref()` upgrades **and** `ch.alive.load(Ordering::Acquire)` is `true`. Once the owning `RuntimeObjectOwner` expires (`OwnerLease::drop`, `object_owner.rs:95-101`, which sets `alive = false` and drops its `Arc`), any foreign thread dropping the final COM reference (or dropping a `Send` `SafeArray` holding that `ObjectRef`) falls straight through to `free_compat_box_on_owner_thread(owner)` (`object_ref.rs:1573`) **on the foreign thread**.
  3. `free_compat_box_on_owner_thread` (`object_ref.rs:1303-1323`) drops three `!Send` `std::rc` handles stored in `CompatObjectBase`: `invoker: RefCell<Option<std::rc::Weak<RefCell<dyn MemberInvoker>>>>` (`:1151`), `native_state: RefCell<Option<NativeObjectState>>` containing `Rc<dyn Any>` (`:1037, :1156`), and `listener: OnceCell<std::rc::Rc<()>>` (`:1175`). If the owning VBA thread still holds any clone of those `Rc`s (e.g., `local_state`, `MemberInvoker` session handle, or `Listener` weak handle), dropping them on the foreign thread performs **unsynchronized non-atomic refcount decrements** — immediate data-race UB and potential use-after-free. It also releases STA COM `event_sinks` and field `ObjectRef`s off-apartment.
  4. Independently, a `SafeArray` holding foreign STA COM `VT_DISPATCH`/`VT_UNKNOWN` objects (e.g., Excel `Range`/`Worksheet`) violates COM STA apartment affinity when dropped on another thread via `unsafe impl Send for SafeArray`.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1151-1175` (`CompatObjectBase` `!Send` fields)
  - `CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1303-1323` (`free_compat_box_on_owner_thread`)
  - `CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1559-1575` (`compat_release` fallback after owner expiry)
  - `CalcVBA/crates/calcvba-automation/src/safe_array.rs:278-293` (`SAFETY: ASSUMPTION` `unsafe impl Send/Sync for SafeArray`)
- **Minimal Fix:**
  - In `compat_release` (`object_ref.rs:1559-1575`), when `!on_owner_thread` and the owner channel is dead/gone, **never** run `free_compat_box_on_owner_thread` on the foreign thread: either keep a global per-thread orphan drop queue drained on thread exit / never drop `!Send` `Rc` fields from a foreign thread (quarantining/leaking the expired foreign-released box rather than causing a data race on `Rc`), or replace `Rc`/`Weak` in `CompatObjectBase` with `Arc`/thread-validated handles.
  - Remove `unsafe impl Send for SafeArray` and `unsafe impl Sync for SafeArray` (or split out a `SendSafeArray` wrapper that rejects `VT_DISPATCH`/`VT_UNKNOWN`/`VT_VARIANT`/object-bearing UDTs at construction).

---

#### 2. **[CRITICAL] Missing `catch_unwind` Across ~40 `extern "system"` COM VTable Entry Points** (`CalcVBA/crates/calcvba-runtime/src/class_dispatch.rs:1007`, `CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1184,1459,1467`)
- **Failure Mechanism:**
  Unwinding a Rust panic across an `extern "system"` (non-`"system-unwind"`) boundary is immediate UB / process abort. While `slot_thunks.rs:175` explicitly wraps early-bound dispatch in `catch_unwind` (*"A panic must not unwind into the foreign caller"*), **none** of the remaining ~40 `extern "system"` COM vtable methods in `calcvba-runtime` or `automation_record.rs` (outside `clear`/`copy`) guard against panics, and multiple reachable panic paths exist inside them:
  1. `compat_invoke` (`class_dispatch.rs:1007`) and `impl_invoke` (`implements.rs:290`) call `invoke_on_interface` (`class_dispatch.rs:1046-1185`), which invokes arbitrary VM3/JIT/host executors (`invoke_object_member`), calls panicking `SafeArray::from_variants(tail)` (`:1140`), calls panicking `Variant::clone()` (`:804, :826, :840`, `automation_record.rs:1751`), and borrows `RefCell`s (`:991`, `oleaut.rs:626`).
  2. `compat_release` (`object_ref.rs:1467`) and delegating faces (`impl_release`, `support_error_info_release`, `cpc_release`, `cp_release`) invoke `parked_termination_hook()` (`object_ref.rs:1537`) and `free_compat_box_on_owner_thread` (`:1573`), which borrow `fields`/`native_state`/`invoker`/`event_sinks` `RefCell`s and run arbitrary destructors.
  3. `type_info_get_names` (`type_info.rs:598`, calling `BStr::from(name)` -> `.expect()` at `:653`), `type_info_get_documentation` (`type_info.rs:759`, calling `BStr::from(name)` at `:800`), `type_info_invoke` (`:725`), `cp_advise`/`cp_unadvise`/`cp_enum_connections` (`connection_point.rs:344,417,449`, calling `event_sinks.borrow*()`), `enum_cp_*`/`enum_connections_*`, and `error_info_*` (`error_info.rs:58-274`).
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/class_dispatch.rs:259,273,382,1007`
  - `CalcVBA/crates/calcvba-runtime/src/class_dispatch/implements.rs:186,200,210,220,234,265,290`
  - `CalcVBA/crates/calcvba-runtime/src/class_dispatch/connection_point.rs:155..914`
  - `CalcVBA/crates/calcvba-runtime/src/class_dispatch/type_info.rs:480..932` (esp. `:653, :800`)
  - `CalcVBA/crates/calcvba-runtime/src/class_dispatch/error_info.rs:58..274`
  - `CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1184,1459,1467`
- **Minimal Fix:**
  Wrap every `extern "system"` COM vtable function body in a `catch_unwind(AssertUnwindSafe(...))` helper returning `E_FAIL` (for `HResult` methods) or `0` (for `u32` `AddRef`/`Release` methods, or `()` for void `Release*` methods). Replace `BStr::from(name).into_raw_bstr()` in `type_info_get_names` / `type_info_get_documentation` with fallible `BStr::from_utf16_units` (or `oleaut::sys_alloc_string_byte_len`) returning `E_OUTOFMEMORY` after freeing any previously written BSTRs on failure.

---

#### 3. **[CRITICAL] `AutomationRecord::read` and `AutomationRecordArray::read` Raw-Copy Borrowed `Object` / `DynamicArray` Pointers Into New `VbaRecord`, Causing Double-Free / UAF** (`CalcVBA/crates/calcvba-runtime/src/pointer_helpers.rs:329-333,485-498,572-674`)
- **Failure Mechanism:**
  1. In `pointer_helpers.rs:329-333`, `project_field` handles `Field::Object | Field::DynamicArray { .. }` by executing a raw `ptr::copy_nonoverlapping(src, dst, size_of::<*const ()>())` with no `AddRef` and no `SafeArrayCopy` (comment: *"The projection borrows object and array pointers: it holds no reference of its own and never releases them"*).
  2. Correspondingly, `owners` (`pointer_helpers.rs:360-396`) omits `Field::Object` and `Field::DynamicArray` from `AutomationRecord.owners` and from `AutomationRecordArray`'s `IRecordInfo` descriptor (`:573-584`).
  3. However, `AutomationRecord::read(&self)` (`:485-498`) and `AutomationRecordArray::read(&self)` (`:622-674`) allocate a **brand-new** `VbaRecord::new_default(self.layout.clone())` and run `project_record(..., Representation::Canonical)` (`:489, :656`) into it. Because `project_field` still takes the raw `ptr::copy_nonoverlapping` arm when `to == Representation::Canonical`, the newly returned `VbaRecord` takes **owning** custody of the exact same `IUnknown*` (with refcount still 1) or `SAFEARRAY*` already owned by the original `VbaRecord`!
  4. When both the original `VbaRecord` and the read-back `VbaRecord` drop (`vba_record.rs:1693-1706`), `SafeArrayDestroy` is called **twice** on the same `SAFEARRAY*` (immediate double-free / heap corruption) and `IUnknown::Release` is called **twice** for one reference (immediate UAF).
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/pointer_helpers.rs:329-333` (`project_field` raw copy for `Field::Object | Field::DynamicArray`)
  - `CalcVBA/crates/calcvba-runtime/src/pointer_helpers.rs:360-396` (`owners` omits `Object` and `DynamicArray`)
  - `CalcVBA/crates/calcvba-runtime/src/pointer_helpers.rs:485-498` (`AutomationRecord::read`)
  - `CalcVBA/crates/calcvba-runtime/src/pointer_helpers.rs:572-674` (`AutomationRecordArray::from_array` and `read`)
- **Minimal Fix:**
  When `to == Representation::Canonical` in `project_field`:
  - For `Field::Object`: `ObjectRef::from_raw_iunknown_addref` (taking a new COM reference) before storing into `dst` (releasing any prior `dst` reference).
  - For `Field::DynamicArray { element }`: `SafeArray::try_clone_from_raw_safearray(raw, element.array_record_layout())` (deep-cloning into a new owned descriptor) before storing into `dst` (dropping any prior `dst` descriptor).
  Also either include `Object` and `DynamicArray` properly in `AutomationRecord::from_record` / `owners` / `Drop` or reject `Field::Object`/`Field::DynamicArray` when projecting into `AutomationRecordArray` (where `SafeArrayPutElement` / `SafeArrayCopy` requires owning descriptors).

---

#### 4. **[CRITICAL] `libffi` Return-Value ABI Violation & Unguarded `extern "C"` Entry in Linux `AddressOf` Callback Thunks** (`CalcVBA/crates/calcvba-runtime/src/callback_thunks/linux.rs:96-136`)
- **Failure Mechanism:**
  1. Per the `libffi` closure ABI (`ffi_prep_closure_loc`), for any integral return type narrower than `sizeof(ffi_arg)` (8 bytes on x86-64 Linux), the closure callback **must** write a full-width `ffi_arg` (`u64`, zero-extended for unsigned) or `ffi_sarg` (`i64`, sign-extended for signed) into `result`, because `libffi`'s x86-64 trampoline (`ffi_closure_unix64_inner`) loads all 64 bits from `*result` into `%rax`.
  2. `CallbackType::write` (`callback_thunks/linux.rs:96-106`) instead writes only `u8` (1 byte), `i16` (2 bytes), or `i32` (4 bytes) to `result`. This leaves the upper 56/48/32 bits of `result` as **uninitialized stack memory**, corrupting return values (especially negative `Integer`/`Long` values whose upper bits are garbage instead of sign-extended) and leaking uninitialized stack bytes into `%rax`.
  3. Additionally, `unsafe extern "C" fn callback` (`linux.rs:109-136`) calls `thread::current().id()`, allocates a `Vec<isize>`, and invokes `invoke_slot` (`callback_thunks.rs:247-257`) which accesses `CALLBACK_SLOTS.with(|slots| slots.borrow()...)` **outside** `catch_unwind`. If TLS is unavailable during teardown or `CALLBACK_SLOTS` is borrowed, the panic unwinds directly across `extern "C"` (and similarly on Windows `thunk_00..thunk_31`, `callback_thunks.rs:248-257` runs outside `catch_unwind`), causing UB/abort.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/callback_thunks/linux.rs:96-106` (`CallbackType::write`)
  - `CalcVBA/crates/calcvba-runtime/src/callback_thunks/linux.rs:109-136` (`callback`)
  - `CalcVBA/crates/calcvba-runtime/src/callback_thunks.rs:247-264` (`invoke_slot` TLS access outside `catch_unwind`)
- **Minimal Fix:**
  - In `CallbackType::write`, write full-width `libffi::raw::ffi_arg` / `ffi_sarg`:
    - `Self::Byte => result.cast::<libffi::raw::ffi_arg>().write(u64::from(value as u8))`
    - `Self::Integer => result.cast::<libffi::raw::ffi_sarg>().write(i64::from(value as i16))`
    - `Self::Long => result.cast::<libffi::raw::ffi_sarg>().write(i64::from(value as i32))`
    - `Self::LongLong => result.cast::<libffi::raw::ffi_sarg>().write(value as i64)`
  - Wrap the entire body of `linux::callback` and `invoke_slot` (using `CALLBACK_SLOTS.try_with` + `try_borrow`) in `catch_unwind`.

---

#### 5. **[CRITICAL] Null-Pointer Dereference / UB in `SafeArray::resize_last_dimension` and `SafeArray::joined_text` on Shape-Only (`pv_data == null`) Arrays** (`CalcVBA/crates/calcvba-automation/src/safe_array.rs:1710-1743,2317-2376`)
- **Failure Mechanism:**
  `SafeArray::vector(len)`, `SafeArray::from_shape(bounds)`, and `SafeArray::from_shape_typed(bounds, vt)` (`safe_array.rs:1768-1776, 1833-1848`) construct valid `SafeArray` instances with `len > 0` and **`pv_data == null`** (`Payload::None`). Two public safe methods omit the `data.is_null()` guard that every other accessor (`element_address`, `try_variant_elements`, `variant_element`) enforces:
  1. `SafeArray::resize_last_dimension` (`safe_array.rs:2317-2376`): Despite its doc comment (`:2312-2313`) explicitly promising to return `false` when "not allocated", it never checks `self.data().is_null()`. On a shape-only array with `old_len > 0`, `other` is allocated with non-null `pv_data`, `self.swap_storage(&mut other)` swaps `NULL` into `other.pv_data`, `kept = old_len.min(len) * element_size_of(self) > 0`, and lines 2370-2372 execute `to.copy_from_nonoverlapping(NULL, kept)` and `NULL.write_bytes(0, kept)` — **immediate UB / segfault**. Furthermore, `resize_last_dimension` (and `swap_storage` at `:2276`) never checks `is_locked_raw`, so calling it directly on a locked `SafeArray` swaps the locked `pv_data` into `other` (whose `c_locks == 0`) and immediately frees it on return — **use-after-free** for any held `ArrayLock`/ByRef pointer!
  2. `SafeArray::joined_text` (`safe_array.rs:1710-1743`): Never checks `data.is_null()` when `count > 0`. For `VT_VARIANT_VALUE`, line 1730 executes `core::slice::from_raw_parts(NULL, count)` (immediate UB) and iterates over it; for `VT_BSTR_VALUE`, line 1723 dereferences `NULL` (segfault).
- **Code Reference:**
  - `CalcVBA/crates/calcvba-automation/src/safe_array.rs:1710-1743` (`SafeArray::joined_text`)
  - `CalcVBA/crates/calcvba-automation/src/safe_array.rs:2276-2376` (`SafeArray::swap_storage`, `SafeArray::resize_last_dimension`)
- **Minimal Fix:**
  - In `resize_last_dimension`: add `if self.data().is_null() || unsafe { is_locked_raw(self.header.as_ptr().cast()) } { return false; }` before allocating `other`. (In `swap_storage`: also reject if either `self` or `other` is locked.)
  - In `joined_text`: add `if data.is_null() { return None; }` immediately after `let data = self.data();`.

---

#### 6. **[CRITICAL] Stacked/Tree Borrows Aliasing UB in `VbaRecord::checked_field_by_index` (`self.data.as_slice()` Invalidating `self.start`) and `Variant::as_variant_cell_ptr(&self) -> *mut c_void`** (`CalcVBA/crates/calcvba-automation/src/vba_record.rs:1111,1131-1138`, `CalcVBA/crates/calcvba-automation/src/variant.rs:1023-1025`)
- **Failure Mechanism:**
  Two distinct Stacked/Tree Borrows aliasing violations occur in hot production paths:
  1. **`VbaRecord` (`vba_record.rs:344-350, 940-945, 1111, 1131-1138`):** `VbaRecord::new_default` stores both `data: Vec<u64>` and a cached raw pointer `start: *mut u8 = data.as_mut_ptr().cast()`. Every call to `field_mut_ptr_by_index` (`:1131`, called by `write_field_variant`, `field_mut_ptr`, `write_array_field_element`) first calls `self.checked_field_by_index(index)`, which at line 1111 executes `core::mem::size_of_val(self.data.as_slice())`. Constructing `&[u64]` over `self.data` retags the entire heap buffer as `SharedReadOnly` (freezing/popping `self.start`'s `SharedReadWrite` provenance under Stacked and Tree Borrows). Line 1137 then returns `self.start.add(offset)` and callers write through it — immediate aliasing UB. (Additionally, moving `VbaRecord` by value moves `data: Vec<u64>` whose internal `Unique` pointer retags the allocation, invalidating the self-referential `start` pointer.)
  2. **`Variant::as_variant_cell_ptr` (`variant.rs:1023-1025`):** Takes `&self` (immutable shared reference, with no `UnsafeCell` inside `Variant`) and returns `(self as *const Self).cast_mut().cast::<c_void>()`. Callers actively **mutate** through this `SharedReadOnly`-derived pointer:
     - `CalcVBA/crates/calcvba-hal/src/adapters/standard/com.rs:298-330`: builds `let cells: Vec<Variant>`, takes `cells[owner[index]].as_variant_cell_ptr()`, wraps it in `Variant::by_ref(0x0C, ...)`, and passes it to `host.invoke_object` which writes back into `cells` (while `call_args` also holds `&cells[index]`)!
     - `CalcVBA/crates/calcvba-com/src/automation/early.rs:530-539`: takes `temps[index].as_variant_cell_ptr()` to construct writable `VT_BYREF` cells passed to COM early-bound calls.
     Writing through a pointer derived from `&T` without `UnsafeCell` is immediate UB under Rust's aliasing model and LLVM `readonly`/`noalias`.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-automation/src/vba_record.rs:344-350, 940-945, 1108-1138` (`VbaRecord`, `checked_field_by_index`, `field_mut_ptr_by_index`)
  - `CalcVBA/crates/calcvba-automation/src/variant.rs:1023-1025` (`Variant::as_variant_cell_ptr`)
  - Verified callers: `CalcVBA/crates/calcvba-hal/src/adapters/standard/com.rs:308`, `CalcVBA/crates/calcvba-com/src/automation/early.rs:530`
- **Minimal Fix:**
  - In `vba_record.rs:1111`: immediately replace `core::mem::size_of_val(self.data.as_slice())` with `self.data.len() * core::mem::size_of::<u64>()`, and replace `data: Vec<u64>` with raw `owned_words: usize` (allocating/deallocating `start` directly via `std::alloc` with `align_of::<u64>()` so no `Vec`/`Unique` aliases `start` while preserving `START_OFFSET`).
  - Split `Variant::as_variant_cell_ptr` into `as_variant_cell_const_ptr(&self) -> *const c_void` and `as_variant_cell_mut_ptr(&mut self) -> *mut c_void`, and update ByRef staging callers (`hal/com.rs`, `com/early.rs`) to use `Vec<UnsafeCell<Variant>>` or raw `as_mut_ptr()` indexing.

---

### HIGH

#### 7. **[HIGH] Unchecked `TASK_HEADER + size` Integer Overflow in `oleaut::co_task_mem_alloc` Causing Zero-Size `alloc` UB / Heap Buffer Overflow** (`CalcVBA/crates/calcvba-automation/src/oleaut.rs:84-99`)
- **Failure Mechanism:**
  On non-Windows targets, `co_task_mem_alloc(size)` computes `std::alloc::Layout::from_size_align(TASK_HEADER + size, 16)` (`oleaut.rs:86`) with unchecked addition (`TASK_HEADER = 16`).
  - In release builds: `size = usize::MAX - 15` wraps `TASK_HEADER + size` to **`0`**, passing a zero-sized `Layout` to `std::alloc::alloc` (**immediate UB**). `size = usize::MAX - 10` wraps to `6`, allocating a 6-byte block and then executing `base.cast::<usize>().write(size)` (8-byte **heap buffer overflow**) and returning `base.add(16)` (10 bytes past the end of the allocation).
  - In debug builds: panics on overflow — and `co_task_mem_alloc` is called directly from `unsafe extern "system" fn create` (`automation_record.rs:505`), which has no `catch_unwind` (panic across FFI = UB).
- **Code Reference:**
  - `CalcVBA/crates/calcvba-automation/src/oleaut.rs:75-99` (`co_task_mem_alloc`)
- **Minimal Fix:**
  Replace line 86 with:
  ```rust
  let Some(total) = TASK_HEADER.checked_add(size) else {
      return core::ptr::null_mut();
  };
  let Ok(layout) = std::alloc::Layout::from_size_align(total, 16) else {
      return core::ptr::null_mut();
  };
  ```

---

#### 8. **[HIGH] `adoptable_vt` Accepts `VT_ARRAY | VT_ERROR` (`0x200A`) While `SafeArrayElementKind` Rejects It — Permanent Leak on Drop and Panic on Clone/Eq/Debug** (`CalcVBA/crates/calcvba-automation/src/variant.rs:735-746`, `CalcVBA/crates/calcvba-automation/src/safe_array.rs:180-204,2432-2443`)
- **Failure Mechanism:**
  1. `adoptable_vt` (`variant.rs:737`) defines `array_element = matches!(element, 0x02..=0x0B | 0x0D | 0x0E | 0x11 | 0x14 | 0x0C)`, which **includes `0x0A` (`VT_ERROR`)**. Thus `Variant::adopt_automation` / `Variant::adopt_automation_cell` accepts a COM-returned `SAFEARRAY(VT_ERROR)` (`0x200A`).
  2. However, `SafeArrayElementKind::from_vartype` (`safe_array.rs:180-204`) has **no variant for `0x000A` (`VT_ERROR`)** and returns `None`.
  3. When the adopted `Variant` is dropped (`variant.rs:2676-2685`), `SafeArray::from_raw_safearray_owned(raw, None)` sees `array.element_kind().is_none()` (`safe_array.rs:2438`), wraps `array` in `ManuallyDrop`, and returns `None` — **silently leaking the entire `SAFEARRAY` and leaving `live_counters` unbalanced**.
  4. When the adopted `Variant` is cloned (`Variant::clone`), compared (`Variant::eq`), or formatted (`Debug::fmt`), `try_clone`/`as_safearray` fails with `"unsupported SAFEARRAY element type"` and immediately **panics** at `.expect(...)` (`variant.rs:1842, 2649`).
- **Code Reference:**
  - `CalcVBA/crates/calcvba-automation/src/variant.rs:735-746` (`adoptable_vt`), `:2676-2685` (`drop_slow`), `:1840-1843, 2647-2650`
  - `CalcVBA/crates/calcvba-automation/src/safe_array.rs:156-204` (`SafeArrayElementKind`), `:2432-2443` (`from_raw_safearray_owned`)
- **Minimal Fix:**
  Add `VT_ERROR_VALUE = 0x000A` (`SafeArrayElementKind::Error`, 4-byte `i32` SCODE decoded/encoded via `Variant::from_scode` / `as_scode`) to `SafeArrayElementKind` and `decode_element_variant` / `encode_element_variant` / `replace_element_variant` / `kind_vartype` (matching Excel's `CVErr` array support).

---

#### 9. **[HIGH] Re-Entrant `RefCell::borrow_mut()` Panics and `&mut` Aliasing Across Drop / COM Callbacks in `object_ref.rs`, `connection_point.rs`, and `oleaut.rs`** (`CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1099,1309,1596,1775`, `CalcVBA/crates/calcvba-runtime/src/class_dispatch/connection_point.rs:472,828,952`, `CalcVBA/crates/calcvba-automation/src/oleaut.rs:572,626`)
- **Failure Mechanism:**
  Four production paths hold a `RefCell` borrow guard (or `&mut` reference) across external COM calls or `Variant::drop` (which executes COM `Release` and `parked_termination_hook()`):
  1. **`object_ref.rs:1099, 1309-1310, 1596, 1775-1778`:** `ProjectFieldStore::set` (`**cell = value`), `ProjectFieldStore::clear` (`dense.clear(); overflow.clear()`), `borrow_project_field_set_trivial` (`cell.copy_trivial_from(src)`), and `free_compat_box_on_owner_thread` (`native_state.borrow_mut().take()`) all drop old `Variant`s / `NativeObjectState` **while holding `(*owner).fields.borrow_mut()` / `native_state.borrow_mut()`**. If dropping an object field triggers `parked_termination_hook()` (`Class_Terminate` reading/writing a field on `owner`) or a foreign COM `Release` calling back into `owner`, `(*owner).fields.borrow*()` panics with `BorrowMutError` (crossing `extern "system"` -> UB if inside COM).
  2. **`connection_point.rs:472-485` (`cp_enum_connections`) and `:952-962` (`fire_connection_point_event_for_owner`):** Both hold `(*owner).event_sinks.borrow()` while calling foreign COM `add_ref_com(sink.dispatch)`. If a sink's `AddRef` re-entrantly calls `Advise`/`Unadvise`, `event_sinks.borrow_mut()` panics across `extern "system"` -> UB.
  3. **`connection_point.rs:828-840` (`enum_connections_next`):** Holds `let enumerator = &mut *this.cast::<EnumConnections>()` while calling foreign COM `add_ref_com(entry.dispatch)` (`:835`). Any re-entrant call to `IEnumConnections` creates aliasing `&mut EnumConnections` -> Stacked/Tree Borrows UB.
  4. **`oleaut.rs:572-581, 623-628` (`ThreadErrorInfoSlot::replace` / `set_error_info` on non-Windows):** Holds `THREAD_ERROR_INFO.borrow_mut()` while calling `((*vtbl).release)(prev)`. If releasing the previous `IErrorInfo*` invokes `set_error_info` or `get_error_info`, `THREAD_ERROR_INFO` panics with `BorrowMutError`!
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1061-1119, 1308-1310, 1593-1598, 1774-1784`
  - `CalcVBA/crates/calcvba-runtime/src/class_dispatch/connection_point.rs:472-485, 828-842, 952-962`
  - `CalcVBA/crates/calcvba-automation/src/oleaut.rs:572-581, 623-628`
- **Minimal Fix:**
  - In `ProjectFieldStore::set` / `borrow_project_field_set_trivial` / `free_compat_box_on_owner_thread`: swap out the old `Variant` or `std::mem::take` the whole store/option, drop the `RefCell` guard first, and then drop the extracted value(s).
  - In `cp_enum_connections` and `fire_connection_point_event_for_owner`: copy the raw pointer list, drop the `event_sinks` `RefCell` borrow, and then call `add_ref_com`? (Better: keep a strong refcount or snapshot under `RefCell`, and in `enum_connections_next` avoid holding `&mut EnumConnections` across `add_ref_com` by using raw pointer / `Cell<usize>` for `index`.)
  - In `oleaut.rs:572-628`: replace `RefCell<ThreadErrorInfoSlot>` with `Cell<*mut c_void>` (or extract `prev` inside `THREAD_ERROR_INFO.with`, drop the borrow, then call `((*vtbl).release)(prev)`).

---

#### 10. **[HIGH] TOCTOU Race Between `SafeArray::drop` and `unlock_raw` (Permanent Orphan Leak) and Unchecked `c_locks` Overflow (UAF)** (`CalcVBA/crates/calcvba-automation/src/safe_array.rs:3458-3463,3529-3571`)
- **Failure Mechanism:**
  `SafeArray` is `Send + Sync`, `ArrayLock` is `Send`, and `c_locks_cell` (`safe_array.rs:3535`) explicitly documents concurrent cross-thread locking.
  1. **TOCTOU Leak:** Initially `c_locks == 1`. Thread A enters `SafeArray::drop`, loads `c_locks == 1 > 0` (`:3458`). Before Thread A executes `orphans::park(...)` (`:3461`), Thread B executes `unlock_raw`: decrements `c_locks` from `1` to `0` (`:3556-3563`), calls `orphans::take(raw)` (`:3566`) -> returns `None` (not parked yet), and returns. Thread A then calls `orphans::park(raw, record)` and returns. The `SafeArray`, its payload, all its elements, and its entry in the global `ORPHANS` `Vec` are now **permanently leaked**.
  2. **Refcount Overflow UAF:** `lock_raw` (`:3532`) executes `fetch_add(1, AcqRel)` without overflow checking. Wrapping `u32::MAX -> 0` causes `SafeArray::drop` to observe `c_locks == 0` and immediately free the descriptor and payload while `ArrayLock`s remain live -> **UAF** on `unlock_raw` and on any ByRef pointer into the array.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-automation/src/safe_array.rs:3458-3463` (`SafeArray::drop`)
  - `CalcVBA/crates/calcvba-automation/src/safe_array.rs:3502-3571` (`orphans`, `lock_raw`, `unlock_raw`)
- **Minimal Fix:**
  - In `SafeArray::drop`: acquire `ORPHANS.lock()`, re-check `c_locks_cell(header).load(Acquire) > 0` **under the mutex** (pushing to `ORPHANS` while still holding the lock if `> 0`, otherwise releasing the lock and freeing). In `unlock_raw`: after `fetch_sub` transitions `1 -> 0` with `AcqRel`, acquire `ORPHANS.lock()` and remove if present — the mutex linearizes `park` and `take`, eliminating the lost-wakeup window.
  - In `lock_raw`: use `fetch_update` or check `prev == u32::MAX` and abort (`std::process::abort()`) on overflow.

---

#### 11. **[HIGH] Automation `VARIANT` Marshalling Bugs in `automation_record.rs`: Fixed-Size Array Leak on Windows, Raw `Box<VbaRecord>` Escape, Panicking `clone()`, and Unvalidated `VariantCopyInd` Outputs** (`CalcVBA/crates/calcvba-automation/src/automation_record.rs:1582-1588,1691-1696,1751-1759,1885-1892`)
- **Failure Mechanism:**
  Four concrete failure paths in `automation_record.rs`:
  1. **Fixed-Size `SAFEARRAY(VT_VARIANT)` Leak on Windows (`:1582-1588`):** `project_variant_safearray_to_automation` sets `FADF_STATIC | FADF_FIXEDSIZE` via `.with_fixed_size(fixed)` on the newly created `out_sa` before wrapping it in `SafeArrayRollbackGuard(out_raw)`. On Windows, `oleaut32!SafeArrayDestroy` refuses to destroy descriptors with `FADF_FIXEDSIZE` (returning `E_INVALIDARG`). Both `SafeArrayRollbackGuard::drop` (`:794`, ignoring the `HRESULT`) and `AutomationVariant::drop` -> `clear_automation_variant_cell` -> `VariantClear` (`:1687`) therefore **fail and permanently leak** every projected fixed-size `SAFEARRAY(VT_VARIANT)`.
  2. **Internal `VbaRecord` (`Box<VbaRecord>`, `pRecInfo == NULL`) and `ProcRef` Escape (`:1751-1759`):** `write_runtime_variant_to_automation_cell` only intercepts `VT_ARRAY_RECORD` and `VT_ARRAY_VARIANT`; for a scalar `VarType::Record` (engine UDT where `pvRecord` is a Rust `Box<VbaRecord>` and `pRecInfo` is null) or `VarType::ProcRef` (`0xFFF0`), it falls through to line 1751, clones `value`, and writes raw Rust `Box<VbaRecord>` bytes into the outbound Automation `VARIANT` cell! External COM callers (`oleaut32!VariantCopy`/`VariantClear`) cannot interpret `Box<VbaRecord>`, leaking or corrupting memory. Line 1751 also calls panicking `value.clone()` instead of fallible `value.try_clone().map_err(|_| E_OUTOFMEMORY)?`.
  3. **Unvalidated `VARTYPE` Panic & Counter Imbalance (`:1885-1892`, `:1691-1696`, and `pointer_helpers.rs:117`):** `automation_variant_to_runtime_variant` executes `VariantCopyInd(&mut copied, cur)` directly into a `Variant` without checking `VarType::from_u16(copied.raw_vt())` (and without accounting `live_counters` on Windows). If a COM caller passes any Windows Automation `VARTYPE` unknown to `VarType` (e.g., `VT_LPWSTR`, `VT_FILETIME`, `VT_CLSID`, `VT_ARRAY | VT_LPSTR`), `VariantCopyInd` succeeds and the next `vtype()` call or `Variant::drop` **panics** (`"VariantCore holds an unsupported VARTYPE"`). Similarly, `clear_automation_variant_cell` (`:1691-1695`) drops arbitrary foreign `VARIANT`s via `Variant::drop` instead of `oleaut::variant_clear` (panicking on unsupported foreign `VARTYPE`s and leaking depth->16 nested Automation `0x2024` arrays because `variant_safearray_needs_projection` caps recursion at depth 16 at `:1525`). Same unvalidated `VariantCore` read occurs in `pointer_helpers.rs:117` (`value_from_native`).
- **Code Reference:**
  - `CalcVBA/crates/calcvba-automation/src/automation_record.rs:1525, 1582-1588, 1656-1696, 1751-1759, 1885-1892`
  - `CalcVBA/crates/calcvba-runtime/src/pointer_helpers.rs:115-122` (`value_from_native`)
- **Minimal Fix:**
  - In `SafeArrayRollbackGuard::drop` and `clear_automation_variant_cell`, clear `FADF_STATIC | FADF_FIXEDSIZE` before calling `SafeArrayDestroy` / `VariantClear` (just as `AutomationRecordArraySlot::drop` does at `:2001-2004`).
  - In `write_runtime_variant_to_automation_cell`: reject `VarType::ProcRef` and `VbaRecord` (with `pRecInfo == null`) with `DISP_E_TYPEMISMATCH` (or project `VbaRecord` to `ComRecord` via `create_record_info_for_layout`), and replace `value.clone()` with `value.try_clone().map_err(|_| E_OUTOFMEMORY)?`.
  - In `automation_variant_to_runtime_variant` (`:1885-1892`): copy into a raw `[u8; VARIANT_SIZE]` / `MaybeUninit<VariantCore>` via `VariantCopyInd`, validate `adoptable_vt` / `VarType::from_u16` (clearing via `oleaut::variant_clear` and returning `DISP_E_TYPEMISMATCH` if unsupported), and adopt through `Variant::adopt_automation_cell` so `live_counters` stay balanced. In `pointer_helpers.rs:117`, validate `VarType::from_u16` before calling `Variant::from_trusted_cell`.

---

#### 12. **[HIGH] Re-Entrant `&mut` Aliasing UB in `events.rs` & `callback_thunks.rs`, Stale Executor / Signature Reuse in `register_callback_with_signature`, and Non-LIFO Scope UAF** (`CalcVBA/crates/calcvba-runtime/src/events.rs:153-269`, `CalcVBA/crates/calcvba-runtime/src/callback_thunks.rs:171-190,247-264`)
- **Failure Mechanism:**
  1. **Stale Executor UAF & Signature Mismatch (`callback_thunks.rs:182-190`):** When `register_callback_with_signature` is called a second time for the same `(owner, proc_token)`, it increments `entry.ref_count` and returns the existing slot, **silently ignoring the new `executor` pointer and new `signature`**. If a nested caller passes a different stack-allocated `executor` (and the outer registration drops first) or a different `CallbackSignature`, subsequent callbacks dereference a **dangling `executor` pointer (UAF)** or invoke a `libffi` closure with the wrong C ABI!
  2. **Re-Entrant `&mut` Aliasing UB (`callback_thunks.rs:171-176`, `events.rs:241-244, 258-267`):** `invoke_slot` always dereferences `entry.executor.cast::<T>().as_mut()` from the same `NonNull` stored in `CALLBACK_SLOTS`. If a native API (e.g., `SendMessage`, `EnumWindows`, `qsort`) re-entrantly invokes the callback while an outer `invoke_callback(&mut self)` frame is active, two live `&mut T` references alias simultaneously -> immediate Stacked/Tree Borrows UB. Similarly, `events.rs:241-244` explicitly anticipates nested events (*"a nested event re-enters it through the same pointer"*), yet if an outer `deliver_event(&mut self)` / `invoke_member(&mut self)` triggers a second `events::deliver`/`events::invoke_member` without pushing a new `ExecutorScope` reborrowed from its own `&mut self`, `events.rs` materializes a second `&mut dyn EventExecutor` from the original `NonNull` -> **aliasing `&mut` UB**.
  3. **Non-LIFO `ExecutorScope`/`MemberInvokerScope` Drop UAF & Unsafe `detach` (`events.rs:168-173, 197-202, 218-227`):** `Drop` blindly calls `Vec::pop()`, so dropping an outer scope before an inner scope pops the inner scope and leaves the outer scope's now-dangling `NonNull<dyn EventExecutor>` in `EXECUTORS` (UAF on next event/invoke). Additionally, `events::detach(depth)` is a safe `pub fn` that panics if `depth > stack.len()` and silently loses scope registrations if the returned `Detached` is dropped without calling `attach()`.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/callback_thunks.rs:171-190, 247-264`
  - `CalcVBA/crates/calcvba-runtime/src/events.rs:153-202, 214-227, 231-316`
- **Minimal Fix:**
  - In `callback_thunks.rs`: only reuse an existing slot if `owner`, `proc_token`, `executor`, `invoke`, and `signature` ALL match (otherwise allocate a fresh slot), and guard `invoke_slot` against re-entrant `&mut` aliasing (either switch `CallbackExecutor::invoke_callback` to `&self` with interior mutability or re-enter through a reborrowed stack handle).
  - In `events.rs`: store a unique monotonic `u64` token on `ExecutorScope`/`MemberInvokerScope` and remove that exact entry on drop (preventing non-LIFO dangling pointers); either make `EventExecutor`/`MemberInvoker` take `&self` or require every re-entrant host call inside `deliver_event`/`invoke_member` to push a fresh reborrowed `ExecutorScope` and mark the active entry busy in debug/production; add a `Drop` impl to `Detached` (or mark `detach` `unsafe`) and bounds-check `depth`.

---

#### 13. **[HIGH] `IDispatch::Invoke` `write_back_byref_args` Overwrites Aliased `ByRef` Parameters With Stale Values** (`CalcVBA/crates/calcvba-runtime/src/class_dispatch.rs:686-799,1144-1156`)
- **Failure Mechanism:**
  1. `invoke_on_interface` (`class_dispatch.rs:1144`) computes `aliases = compute_byref_aliases(...)` where `aliases[i]` is the lowest parameter index sharing the same `VT_BYREF` storage (`events.rs:55-57`), and passes `&aliases` to `invoke_object_member` (`:1151`).
  2. When a COM caller passes the same variable to two `ByRef` parameters (e.g., `obj.AddBoth(x, x)` so `aliases == [0, 0]`), the executor writes mutations to the canonical slot `args[0]` while `args[1]` retains its pre-call copy.
  3. Unlike `slot_thunks.rs:575` (which explicitly checks `if !by_ref || aliases[index] != index { continue; }`), `write_back_byref_args` (`class_dispatch.rs:731-799`) **never receives `aliases`** and loops over every formal parameter in order `0..slots.len()` (`:747`). It writes the updated `args[0]` back to `*x`, then on `formal = 1` **overwrites `*x` with the stale `args[1]`**, silently destroying the callee's `ByRef` output!
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/class_dispatch.rs:731-799` (`write_back_byref_args`), `:1144-1156` (`invoke_on_interface`)
  - Contrast with `CalcVBA/crates/calcvba-runtime/src/class_dispatch/slot_thunks.rs:573-582`
- **Minimal Fix:**
  Pass `aliases: &[usize]` to `write_back_byref_args` and add `if aliases.get(formal).copied() != Some(formal) { continue; }` at the start of the loop.

---

#### 14. **[HIGH] `fire_connection_point_event_for_owner` Passes Unprojected Runtime `Variant`s to Foreign COM Sinks, Drops Foreign `pVarResult` via `Variant::drop`, and Leaks Sinks on Panic** (`CalcVBA/crates/calcvba-runtime/src/class_dispatch/connection_point.rs:952-1016`)
- **Failure Mechanism:**
  1. **Unprojected Outbound `DISPPARAMS` (`:968-978`):** `rgvarg` is built as `Vec<Variant>` via `args.iter().rev().cloned().collect()` rather than `AutomationVariant::from_runtime`. If `RaiseEvent` passes a UDT array (`VT_ARRAY | VT_RECORD` with internal `Arc<VbaRecordLayout>` in `pRecInfo` tail and no `FADF_RECORD`/`IRecordInfo*`), an engine `VbaRecord` (`Box<VbaRecord>`, `pRecInfo == null`), or an observation-tagged scalar, the foreign COM sink receives raw internal engine pointers; calling `oleaut32!VariantCopy` on them causes memory corruption or crashes.
  2. **Unsafe Foreign `pVarResult` Teardown (`:982, :996, :1008`):** `let mut result = Variant::empty();` is passed as `pVarResult` to the foreign COM sink's `IDispatch::Invoke` and then dropped via `Variant::drop` (`:1008`) rather than `AutomationVariant` / `oleaut::variant_clear`. If a foreign sink returns an unsupported COM `VARTYPE` (e.g., `VT_LPWSTR`), `Variant::drop` panics; if it returns an Automation `VT_ARRAY | VT_RECORD` or `VT_ARRAY | VT_ERROR`, `Variant::drop` leaks it; on Windows, any sink-allocated `BSTR`/`SAFEARRAY` decrements `live_counters` without an increment.
  3. **Sink Leak on Panic (`:952-1015`):** `sinks` is a raw `Vec<*mut c_void>` with manual `release_com(sink)` at `:1006`. If `args.iter().rev().cloned().collect()` panics (`:968`) or `sink.Invoke` unwinds on sink `k`, all remaining `AddRef`'d sink pointers are permanently leaked.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/class_dispatch/connection_point.rs:952-1016` (`fire_connection_point_event_for_owner`)
- **Minimal Fix:**
  - Store snapshotted sinks as `Vec<ObjectRef>` (via `ObjectRef::from_raw_iunknown_owned`) so every sink is RAII-released even on panic or early `?`.
  - Stage outbound `rgvarg` as `Vec<AutomationVariant>` via `AutomationVariant::from_runtime` and stage `result` as `AutomationVariant::empty()` (or clear via `oleaut::variant_clear`).

---

### MEDIUM

#### 15. **[MEDIUM] `Variant::referenced_cell_mut` Safe `&`/`&mut` Aliasing via `clone_reference` and Unbounded `VT_BYREF | VT_VARIANT` Recursion** (`CalcVBA/crates/calcvba-automation/src/variant.rs:1649-1667,1718,1936-1951,2159-2166`)
- **Failure Mechanism:**
  1. `Variant::clone_reference(&self)` (`variant.rs:1649`) is a safe `pub fn` that copies a `VT_BYREF | VT_VARIANT` pointer. Both `referenced_cell(&self) -> &Variant` (`:1936`) and `referenced_cell_mut(&mut self) -> &mut Variant` (`:1945`) are also safe `pub fn`s. Cloning a `VT_BYREF | VT_VARIANT` cell and borrowing `v1.referenced_cell()` while mutating `v2.referenced_cell_mut()` creates simultaneous aliasing `&Variant` and `&mut Variant` to the same target in 100% safe Rust.
  2. `holds_object_through_ref` (`:1664`), `byref_value` (`:1718` -> `try_clone()` -> `byref_value()`), and `array_bounds` (`:2163`) follow `VT_BYREF | VT_VARIANT` pointers recursively with **no depth limit** (unlike `oleaut.rs:187` and `automation_record.rs:1783` which cap at 32 hops). A cyclic `VT_BYREF | VT_VARIANT` from a buggy/hostile COM server causes unbounded recursion and stack overflow.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-automation/src/variant.rs:1649-1667, 1718, 1936-1951, 2159-2166`
- **Minimal Fix:**
  - Bound `VT_BYREF | VT_VARIANT` dereferencing in `holds_object_through_ref`, `byref_value`, and `array_bounds` to 32 hops iteratively.
  - Mark `referenced_cell_mut` `unsafe` (documenting that no aliased `VT_BYREF` to the same target may be borrowed concurrently), or restrict `clone_reference` to `unsafe`.

---

#### 16. **[MEDIUM] Windows x64 `AddressOf` Callback Thunk Hardcodes `a1: u32`, Corrupting Negative Signed `Long` Second Arguments** (`CalcVBA/crates/calcvba-runtime/src/callback_thunks.rs:270-275`)
- **Failure Mechanism:**
  On Windows x86-64, all 32 `AddressOf` callback thunks (`define_callback_thunks!`) are typed as `extern "system" fn(a0: isize, a1: u32, a2: usize, a3: isize) -> isize` (`callback_thunks.rs:270`), passing `a1 as isize` (zero-extended from 32 bits) into `invoke_slot`. While this matches `WNDPROC(HWND, UINT, WPARAM, LPARAM)`, any native Win32/C callback whose second argument is a signed 32-bit `Long` (e.g., `-1i32`) arrives as `+4_294_967_295_isize` (`0x0000_0000_FFFF_FFFF`) instead of `-1_isize`, silently corrupting negative values (and passing >4 integer args or float args silently drops/misreads them).
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/callback_thunks.rs:266-281` (`define_callback_thunks!`)
- **Minimal Fix:**
  Accept all four integer register arguments as `isize` (or use `CallbackSignature` on Windows just as Linux does to sign-extend/zero-extend each argument according to its declared `CallbackType`).

---

#### 17. **[MEDIUM] `FuncDesc::o_vft` (`i16`) and `TypeAttr::cb_size_vft` (`u16`) Silent Integer Truncation on Large Classes (`>= 4096` Slots)** (`CalcVBA/crates/calcvba-runtime/src/class_dispatch/type_info.rs:319,343,371,385`)
- **Failure Mechanism:**
  `build_half` (`type_info.rs:343`) computes `let o_vft = (slot * size_of::<*const c_void>()) as i16;` and (`:371`) `let cb_size_vft = (total_vtable_slots * size_of::<*const c_void>()) as u16;`. On 64-bit targets (`size_of::<*const c_void>() == 8`), `slot >= 4096` (matching `SLOT_THUNK_COUNT = 4096` in `slot_thunks.rs:26`) overflows `i16::MAX` (`32767`), silently wrapping `o_vft` to negative values (`-32768`), and `total_vtable_slots >= 8192` silently wraps `cb_size_vft` modulo 65536. An untrusted `.xlsm` class with 4096+ members causes `ITypeInfo::GetFuncDesc` to publish corrupted negative vtable byte offsets to COM/OLE clients.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/class_dispatch/type_info.rs:319, 342-344, 371, 385`
- **Minimal Fix:**
  Validate or saturate `o_vft` (`i16::try_from(...)`), `cb_size_vft` (`u16::try_from(...)`), `c_params`, and `c_funcs`, rejecting classes whose vtable size exceeds the COM `ITypeInfo` `i16` offset limit at descriptor validation (`class_descriptor.rs`).

---

### LOW

#### 18. **[LOW] `alloc_raw_bstr_filled` Leaks Allocated BSTR Buffer and `live_counters` Entry if `fill` Panics** (`CalcVBA/crates/calcvba-automation/src/bstr.rs:680-723`)
- **Failure Mechanism:**
  Both the Windows (`:690-696`) and non-Windows (`:707-721`) branches of `alloc_raw_bstr_filled` allocate a raw BSTR and increment `live_counters::bstr_allocated()` before invoking `fill(...)`. Its caller `BStr::joined` (`bstr.rs:182-196`) contains two `assert!`s inside `fill` (plus invokes a caller closure `text(index)`). If `fill` panics, the allocated BSTR memory is never freed and `live_counters` stays permanently incremented.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-automation/src/bstr.rs:181-197` (`BStr::joined`), `:680-723` (`alloc_raw_bstr_filled`)
- **Minimal Fix:**
  Wrap the allocated raw pointer in a local `Drop` guard (or `BStr` initialized after writing length prefix and NUL bytes) before calling `fill`, disarming on normal completion.

---

#### 19. **[LOW] `q.parked` (`BTreeMap<i32, SendCompatPtr>`) Leaks Overwritten `CompatObjectBase` on `compat_identity` Collision Across Bundles** (`CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1528-1531`, `CalcVBA/crates/calcvba-runtime/src/object_owner.rs:22,34-36`)
- **Failure Mechanism:**
  `OwnerQueueState.pending` records `(instance_id, bundle_id, route_key)` (`object_owner.rs:34`), acknowledging multi-bundle runs inside one `RuntimeObjectOwner`, while `OwnerQueueState.parked` (`:36`) is keyed solely by `instance_id: i32` and `SendCompatPtr` has no `Drop`. If two bundles under the same owner ever emit the same `instance_id` (`compat_identity`), `q.parked.insert` (`object_ref.rs:1528`) silently drops the old `SendCompatPtr` without freeing the `*mut CompatObjectBase` box (memory leak) and routes `retained_parked_termination_object(instance_id)` / `finish_pending_termination(instance_id)` to the wrong instance.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/object_owner.rs:22, 34-36`
  - `CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1347-1405, 1523-1531`
- **Minimal Fix:**
  Key `q.parked` by `(bundle_id, compat_identity)` (or assert `q.parked.insert(...).is_none()` and make `SendCompatPtr` non-silently-leaking).

---

#### 20. **[LOW] Non-Windows `sys_alloc_string_byte_len` Double-Allocates Temporary `Vec<u8>` & `Variant::byref_value` Drops `VT_UNKNOWN` Tag on Null** (`CalcVBA/crates/calcvba-automation/src/oleaut.rs:28-39`, `CalcVBA/crates/calcvba-automation/src/variant.rs:1710-1715`)
- **Failure Mechanism:**
  1. `oleaut.rs:28-39` (`sys_alloc_string_byte_len` on non-Windows) allocates a full temporary `Vec<u8>` (via `vec![0u8; len as usize]` or `.to_vec()`) and then copies it again into `BStr::from_bytes(&bytes)`. On large `len`, `vec!` aborts the process on OOM instead of returning `null` as `SysAllocStringByteLen` specifies, and doubles peak memory usage.
  2. `variant.rs:1710-1715` (`Variant::byref_value` for `0x09 | 0x0D`) returns `Self::nothing()` (`VT_DISPATCH = 9`) when the referenced pointer is null, even when `vt == 0x0D` (`VT_UNKNOWN`), diverging from `Variant::null_object_with_vt(vt)` used at `variant.rs:1161` and `safe_array.rs:1243`.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-automation/src/oleaut.rs:21-40`
  - `CalcVBA/crates/calcvba-automation/src/variant.rs:1709-1715`
- **Minimal Fix:**
  - Allocate directly via a fallible `alloc_raw_bstr_zeroed(len)` / direct `alloc_raw_bstr_from_bytes(slice)` without the intermediate `Vec<u8>`.
  - Replace `None => Self::nothing()` at `variant.rs:1713` with `None => Self::null_object_with_vt(vt)`.

---

## Cross-Crate Assumptions (For Pass 3 Verification)

The soundness of `calcvba-automation` and `calcvba-runtime` (Slice P2-09) depends on the following unverified cross-crate contracts held by callers/callees in `calcvba-com`, `calcvba-hal`, `calcvba-jit`, `calcvba-vm3`, `calcvba-rt-abi`, `calcvba-host`, `calcvba-comhost`, and `calcvba-native-template`:

1. **`SafeArray` Cross-Thread Ownership (`safe_array.rs:278-293`):**
   Assumes no crate sends a `SafeArray` containing `VT_DISPATCH`/`VT_UNKNOWN` (project `CompatObjectBase` or foreign STA COM objects) or `VT_VARIANT` holding objects across threads and drops it off the owning VBA thread (especially after `RuntimeObjectOwner` expiry). Pass 3 must verify `calcvba-com/src/runtime_state.rs` (`ComEventCallbackValue` `W1-com-007`), `calcvba-service`, `calcvba-host`, and `calcvba-debug-agent`.
2. **Direct JIT Memory Access to `VbaRecord::START_OFFSET`, `ProjectObjectLayout`, and `RuntimeObjectOwner::pending_flag` (`vba_record.rs:989`, `object_ref.rs:1729-1740`, `object_owner.rs:217`):**
   - `calcvba-jit` reads `VbaRecord.start` directly, reads `ProjectFieldStore.cells`/`cell_count` inside `CompatObjectBase.fields: RefCell<ProjectFieldStore>` bypassing `RefCell` borrow tracking, and reads `OwnerTerminationChannel.has_pending` via raw `*const bool`.
   - Pass 3 must verify that JIT compiled code never caches `ProjectFieldStore.cells` across any runtime helper that can grow/reallocate `dense` (`ProjectFieldStore::set`/`cell_ptr`/`clear`), never accesses fields while a `RefCell` mutable borrow is active, and guarantees `RuntimeObjectOwner` outlives any compiled frame reading `pending_flag()`.
3. **`Variant::as_variant_cell_ptr` and `Variant::by_ref` Aliasing & Lifetime (`variant.rs:1023, 1643`):**
   Already disproven at `calcvba-hal/src/adapters/standard/com.rs:308` and `calcvba-com/src/automation/early.rs:530` (Finding 6). Pass 3 must audit all remaining `Variant::by_ref`, `Variant::from_trusted_cell`, `Variant::from_trusted_wire_bytes`, and `Variant::as_variant_cell_ptr` call sites across `calcvba-com`, `calcvba-hal`, `calcvba-rt-abi`, `calcvba-vm3`, and `calcvba-jit` for `SharedReadOnly` mutation UB and target lifetime validity.
4. **TLS Save/Restore Across Parked `corosensei` Coroutines (`events.rs:138, 218`, `object_owner.rs:116-122`, `oleaut.rs:599`, `callback_thunks.rs:96`):**
   `calcvba-jit/src/waiting.rs` detaches/reattaches `events::EXECUTORS`, but slice P2-09 also maintains `CURRENT_OWNER`, `AMBIENT_CHANNEL`, `AMBIENT_INVOKER`, `PARKED_TERMINATION_HOOK` (`object_owner.rs`), `THREAD_ERROR_INFO` (`oleaut.rs`), `BUILT_ON_THREAD` (`bstr.rs`), and `CALLBACK_SLOTS` (`callback_thunks.rs`) in thread-local storage. Pass 3 must verify whether parking a coroutine while another session/run executes on the same thread leaks or corrupts `CURRENT_OWNER`, `THREAD_ERROR_INFO`, or `CALLBACK_SLOTS`.
5. **Process-Global Vtable & `COMPILED_SLOTS` Lifetime (`class_dispatch.rs:76-148`, `implements.rs:49-79`, `type_info.rs:70-134`):**
   `CLASS_DUAL_VTBLS`, `IMPL_VTBLS`, `COMPILED_SLOTS`, and `CLASS_TYPE_INFOS` key on raw descriptor pointer addresses (`usize`) and store raw AOT/JIT function pointers. Assumes `&'static RuntimeClassDescriptor` pointers are never deallocated/reused and compiled slot code pages (`calcvba-native-template`, `calcvba-comhost`, `calcvba-jit`) are never unloaded while any vtable entry references them.
6. **`CompatObjectBase` `instance_id` Uniqueness Across Bundles (`object_ref.rs:1528`, `object_owner.rs:36`):**
   Assumes `calcvba-vm3`, `calcvba-jit`, and `calcvba-native-template` never allocate duplicate `instance_id`s across different `bundle_id`s sharing a single `RuntimeObjectOwner` (otherwise `q.parked` collides and leaks; see Finding 19).
7. **Foreign `SAFEARRAY` Ownership & `FADF_STATIC` Clearing (`safe_array.rs:2432, 3493`, `variant.rs:1069, 1086`):**
   `SafeArray::drop` unconditionally clears `FADF_STATIC_VALUE` before calling `SafeArrayDestroy`. Assumes no caller adopts a truly static-buffer or stack-allocated foreign COM `SAFEARRAY` into `SafeArray::from_raw_safearray_owned` or `Variant::adopt_automation*`, and that all callers clear rejected `VARIANT`s via `oleaut::variant_clear` when `adopt_automation*` returns `Err(vt)`.
8. **Early-Bound `slot_thunks` UDT Layout Compatibility (`slot_thunks.rs:253-259, 318-331`):**
   `read_slot`/`write_slot` for `VT_RECORD` use `VbaRecord::clone_from_raw` / `drop_raw` / `move_into_raw` directly on caller-provided COM UDT memory, assuming the UDT contains no nested `DynamicArray(Record)` (which differs between internal runtime UDT `SAFEARRAY`s and Automation `FADF_RECORD` `SAFEARRAY`s) and that caller/callee share the same allocator for BSTR/SAFEARRAY fields.
