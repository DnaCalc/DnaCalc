# Pass 2 Deep Correctness & Systems Audit — Slice P2-13 (CalcVBA Compiler, Codegen Parity, Eval, Services, Debug & Parsers)

**Repository:** `CalcVBA`
**Scope Audited:**
- `crates/calcvba-jit/src/` (`lowering/defer.rs`, `lowering.rs`, `admission.rs`, `native.rs`, `native_values.rs`, `inline.rs`, `real.rs`, `plan.rs`, `refine.rs`, `frameless.rs`)
- `crates/calcvba-syntax/src/` (`parser.rs`, `green.rs`), `crates/calcvba-bind/src/` (`expr.rs`, `stmt.rs`), `crates/calcvba-ir/src/` (`image.rs`, `packed.rs`, `verify.rs`, `program.rs`)
- `crates/calcvba-eval/src/` (`real/x87.rs`, `real.rs`)
- `crates/calcvba-lib/src/regexp.rs`
- `crates/calcvba-ovba/src/` (`cfb.rs`, `compress.rs`, `directory.rs`, `project.rs`), `crates/calcvba-office/src/` (`lib.rs`, `storage.rs`, `folder.rs`)
- `crates/calcvba-service/src/` (`listen.rs`, `server.rs`, `run.rs`, `bridge.rs`, `main.rs`)
- `crates/calcvba-debug-wire/src/lib.rs`, `crates/calcvba-debug-agent/src/` (`transport.rs`, `attach.rs`, `hosted.rs`, `session.rs`), `crates/calcvba-dap/src/` (`framing.rs`, `lib.rs`)

**Finding Summary:** **1 CRITICAL**, **4 HIGH**, **4 MEDIUM**, **1 LOW** (10 total findings).

---

## Findings

### [CRITICAL] Shared `/tmp/calcvba-debug/<pid>.json` Rendezvous File Race Exposes Debug Bearer Token (`CalcVBA/crates/calcvba-debug-wire/src/lib.rs:664-693`)

- **Failure Mechanism:**
  1. When a CalcVBA host (DNA Calc, Excel XLL, or `calcvba-cli --listen`) enables debugging via `AttachPoint::bind` (`CalcVBA/crates/calcvba-debug-agent/src/attach.rs:37-47`), it writes the loopback port and secret `token` to `rendezvous_path(pid)`, which resolves to `std::env::temp_dir().join("calcvba-debug").join(format!("{pid}.json"))` (`lib.rs:664-668`). On Linux and macOS, `temp_dir()` is the shared world-writable `/tmp`.
  2. `Rendezvous::write` (`lib.rs:672-687`) calls `std::fs::create_dir_all(folder)` (no ownership or `0o700` mode enforcement) and opens `<pid>.json` with `OpenOptions::new().write(true).create(true).truncate(true)` plus `.mode(0o600)` on Unix — **without** `create_new(true)` (`O_EXCL`) and **without** `O_NOFOLLOW`.
  3. On POSIX, the `mode` argument to `open(..., O_CREAT)` is **ignored when the target file already exists**. On a multi-user Unix host, an unprivileged local attacker can pre-create `/tmp/calcvba-debug` (mode `0o777`) and pre-create world-readable `<pid>.json` files (mode `0o644`/`0o666`) for candidate PIDs. When the victim starts a debuggable host, `Rendezvous::write` truncates and writes the loopback port and bearer `token` into the attacker's readable file.
  4. The attacker reads the port and `token`, connects to `127.0.0.1:<port>`, completes `Message::Attach { protocol: 1, token }`, and issues `Command::Evaluate` (Immediate execution) or `Command::ApplyEdits` to run arbitrary VBA (including `Shell` under native host policy) as the victim user.
  5. Symmetrically, `Rendezvous::read(pid)` (`lib.rs:689-693`) reads `/tmp/calcvba-debug/<pid>.json` without checking file or directory ownership (`st_uid == geteuid()`), allowing a local attacker to plant a fake `<pid>.json` that redirects the victim's DAP adapter to an attacker-controlled loopback listener.
  6. Compounding factors: `new_token()` (`lib.rs:697-712`) derives its 128-bit token from `std::collections::hash_map::RandomState` (SipHash-1-3, not a CSPRNG) mixed with `SystemTime::now()`; `Listener::accept_with` (`CalcVBA/crates/calcvba-debug-agent/src/transport.rs:263-265`) uses non-constant-time `token != self.token`; and `Listener::bind` accepts `token: None`, which silently disables authentication completely.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-debug-wire/src/lib.rs:664-693` (`rendezvous_path`, `Rendezvous::write`, `Rendezvous::read`)
  - `CalcVBA/crates/calcvba-debug-wire/src/lib.rs:697-712` (`new_token`)
  - `CalcVBA/crates/calcvba-debug-agent/src/attach.rs:37-47` (`AttachPoint::bind`)
  - `CalcVBA/crates/calcvba-debug-agent/src/transport.rs:213-227,263-265` (`Listener::bind`, `Listener::accept_with`)

- **Minimal Fix:**
  - On Unix, store rendezvous files under a per-user private directory (e.g. `$XDG_RUNTIME_DIR/calcvba-debug` if set and `0o700`-owned by `geteuid()`, otherwise `<temp_dir>/calcvba-debug-<uid>` created with `DirBuilderExt::mode(0o700)` and verified via `symlink_metadata()` to be a non-symlink directory owned by `geteuid()` with `(mode & 0o077) == 0`).
  - Write the rendezvous file via a unique temporary file opened with `create_new(true)`, `mode(0o600)`, and `custom_flags(libc::O_NOFOLLOW)`, then `rename` atomically into place. In `Rendezvous::read`, open with `O_NOFOLLOW` and verify `fstat` ownership (`st_uid == geteuid()`) and permissions (`(mode & 0o077) == 0`) before parsing.
  - Generate `new_token()` from OS CSPRNG (`getrandom` / `BCryptGenRandom` / `/dev/urandom`), compare tokens in constant time, and reject `token: None` in `Listener::bind` unless an explicit `bind_unauthenticated` test-only constructor is used.

---

### [HIGH] Unix Domain Socket `bind` + `chmod 0o600` TOCTOU and Missing Peer UID Verification in `calcvba-service` (`CalcVBA/crates/calcvba-service/src/listen.rs:303-325`)

- **Failure Mechanism:**
  1. `platform::bind` on Unix (`listen.rs:303-308`) calls `UnixListener::bind(endpoint)?` and only afterwards calls `std::fs::set_permissions(&path.0, Permissions::from_mode(0o600))?`.
  2. Between `bind` and `set_permissions`, the socket inode has mode `0o777 & ~umask` (typically `0o755` or `0o775`), allowing another local user to `connect()` during the race window. On Linux/macOS, `chmod 0o600` does **not** disconnect already-connected peers.
  3. `Listener::accept` (`listen.rs:311-316`) performs **no peer credential check** (`SO_PEERCRED` on Linux / `getpeereid` on macOS). Similarly, `platform::client` (`listen.rs:321-324`) performs **no server UID check** before relaying requests over the socket (in contrast to the Windows client at `listen.rs:608-613`, which explicitly checks `calcvba_skills::service::served_by_this_user(&pipe)`).
  4. Once connected, any client can issue `workspace.open_inline` + `run` (`calcvba-service/src/run.rs:180-184`), which executes arbitrary VBA under `HostPolicy::native()` (full OS command execution via `Shell`, `Declare`, and unrestricted filesystem access), or `module.add` (`calcvba-service/src/server.rs:886-945`), which reads or creates arbitrary absolute paths on disk. Winning the `bind`/`chmod` race yields arbitrary code execution as the service owner.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-service/src/listen.rs:303-325` (`platform::bind`, `Listener::accept`, `platform::client`)
  - `CalcVBA/crates/calcvba-service/src/run.rs:180-184` (`Runner::session` using `HostPolicy::native()`)
  - `CalcVBA/crates/calcvba-service/src/server.rs:886-945` (`Server::module_add`)

- **Minimal Fix:**
  - Create the Unix socket inside a `0o700` directory owned by `geteuid()` (verified via `lstat`), or bind to a temporary name in a `0o700` directory, `chmod(0o600)`, and `rename` to `endpoint`.
  - In `Listener::accept` and `platform::client` on Unix, query the peer effective UID (`getsockopt(fd, SOL_SOCKET, SO_PEERCRED, ...)` on Linux; `getpeereid` / `LOCAL_PEERCRED` on macOS) and immediately reject connections where `peer_uid != geteuid()`.

---

### [HIGH] Unbounded Line Reads, Unbounded Inbound Channel, and Unbounded Thread-Per-Connection Spawning in `calcvba-service` (`CalcVBA/crates/calcvba-service/src/listen.rs:73,120,232-266`)

- **Failure Mechanism:**
  1. **Unbounded line allocation (OOM DoS):** `read_lines` (`listen.rs:256-266`) iterates `BufReader::new(reader).lines()` with no line-length cap (unlike `calcvba-debug-wire`'s `MAX_FRAME = 16 MiB`). A peer streaming bytes without `\n` grows a single `String` until the OS OOM-kills `calcvba-service`. The same unbounded `.lines()` pattern appears in `calcvba-service/src/bridge.rs:53,73` and `calcvba-service/src/main.rs:77`.
  2. **Unbounded inbound queue:** `listen_until_idle` (`listen.rs:120`) creates an unbounded `mpsc::channel()` (`tx`). While the single main thread is executing a `run` or compilation request, a client can flood newline-delimited requests into `tx` without backpressure until memory is exhausted.
  3. **Unbounded thread-per-connection spawning:** `accept` (`listen.rs:232-254`) spawns two OS threads for every accepted connection — a writer thread in `Output::new` (`listen.rs:73`) and a reader thread (`listen.rs:246`) — using panicking `thread::spawn` with **no maximum connection limit**. Rapidly opening connections exhausts file descriptors / `RLIMIT_NPROC`, panicking the accept thread (`thread::spawn` fails -> `Err` unwrapped internally) and silently killing connection acceptance.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-service/src/listen.rs:69-82` (`Output::new` writer thread)
  - `CalcVBA/crates/calcvba-service/src/listen.rs:120-121` (unbounded `mpsc::channel()`)
  - `CalcVBA/crates/calcvba-service/src/listen.rs:232-266` (`accept`, `read_lines`)
  - `CalcVBA/crates/calcvba-service/src/bridge.rs:53,73` and `CalcVBA/crates/calcvba-service/src/main.rs:77`

- **Minimal Fix:**
  - Cap line length in `read_lines` (and `bridge.rs` / `main.rs`) using `Read::take(MAX_LINE_BYTES + 1)` + `read_until(b'\n', ...)` (e.g. `MAX_LINE_BYTES = 16 << 20`), closing the connection on overflow.
  - Replace the unbounded `mpsc::channel()` with `mpsc::sync_channel(BOUND)` (e.g. 1024) so fast readers apply natural TCP/socket backpressure.
  - Enforce a maximum concurrent connection limit (e.g. `Arc<AtomicUsize>` checked before spawning, rejecting/closing excess peers) and use `std::thread::Builder::new().spawn(...)` so thread creation failure closes only the rejected client instead of panicking the accept loop.

---

### [HIGH] Unbounded Recursion in `calcvba-syntax` Parser, `GreenNode::drop`, and `calcvba-bind` Causes Stack Overflow on Untrusted VBA (`CalcVBA/crates/calcvba-syntax/src/parser.rs:189-202,586-600`)

- **Failure Mechanism:**
  1. `Parser` (`parser.rs:189-202`) tracks `for_depth` only for `Next` matching and has **no general recursion depth limit**.
  2. Untrusted VBA source (such as a module extracted from an untrusted `.xlsm`/`.xlsb` workbook, well under `calcvba-ovba`'s 4 MiB module limit) triggers deep linear recursion in:
     - `parse_expr_bp_with_options` (`parser.rs:592-597`) via repeated unary operators (`-`, `+`, `Not`: e.g. `x = ` + `"-".repeat(50_000)` + `1`) or nested parenthesized expressions (`parse_primary_expr` -> `LParen` -> `parse_expr` -> `parse_expr_bp(0)`).
     - `parse_block` / `parse_statement` (`parser.rs:2003-2665`) via nested `If` / `For` / `Do` / `While` / `With` / `Select` blocks.
  3. Even if parsing completes on a large stack, `GreenNode` (`calcvba-syntax/src/green.rs:10-16,42-45`) relies on compiler-generated recursive `Drop` over `Vec<GreenChild>` / `Arc<GreenNode>`, and `calcvba-bind` (`expr.rs:42`, `stmt.rs:29`) traverses the CST recursively with no depth bound.
  4. On a default thread stack (1 MiB on Windows, 8 MiB on Linux, ~1 MiB in WASM), ~10,000–50,000 nested tokens trigger an uncatchable stack overflow (`SIGSEGV` / `STATUS_STACK_OVERFLOW`), crashing the host process (DNA Calc, language service, or `calcvba-service`) merely by opening/parsing a workbook before any macro runs.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-syntax/src/parser.rs:189-202` (`Parser` struct — no recursion guard)
  - `CalcVBA/crates/calcvba-syntax/src/parser.rs:586-600,694-826,2003-2665` (recursive expression and block parsers)
  - `CalcVBA/crates/calcvba-syntax/src/green.rs:10-16,42-45` (`GreenNode` / `GreenChild` recursive `Drop`)
  - `CalcVBA/crates/calcvba-bind/src/expr.rs:42`, `CalcVBA/crates/calcvba-bind/src/stmt.rs:29` (`bind_expr`, `bind_block`)

- **Minimal Fix:**
  - Add a `depth: usize` counter to `Parser` with a hard ceiling (e.g. `MAX_PARSE_DEPTH = 256`, matching VBA's practical nesting limits). Increment/decrement via a small RAII guard in `parse_expr_bp_with_options` and `parse_block`; when exceeded, emit a `ParseError`, consume remaining tokens into an `ErrorNode` iteratively, and stop descending.
  - Add an explicit iterative `Drop` implementation on `GreenNode` (using `Arc::try_unwrap` onto a `Vec<GreenNode>` worklist) and a matching depth guard in `calcvba-bind` (`bind_expr` / `bind_block`).

---

### [HIGH] Catastrophic Backtracking (ReDoS) and Unbounded Replacement Expansion in `calcvba-lib/src/regexp.rs` (`CalcVBA/crates/calcvba-lib/src/regexp.rs:176-207`)

- **Failure Mechanism:**
  1. `regexp::dispatch` compiles user/VBA-supplied patterns with `regress::Regex::from_unicode` (`regexp.rs:176,401`), which is a backtracking ECMA-262 engine, and evaluates `regex.find_from_ucs2(&source, 0)` (`regexp.rs:177-182`) with **no backtrack step limit, no pattern complexity limit, and no VM3/JIT step-budget or cancellation check**.
  2. A VBA script running `re.Pattern = "(a+)+$": re.Test(String(40, "a") & "b")` causes exponential `O(2^N)` backtracking inside `regress`, permanently hanging the owning VBA thread (and the host UI / `calcvba-service` main loop / WASM worker) and completely defeating `max_steps` execution budgets.
  3. In `Replace` (`regexp.rs:192-208,414-450`) with `Global = True`, matching an empty pattern (`Pattern = ""`) or short pattern with a replacement containing `$'` / `$\`` or a long string expands `out: Vec<u16>` quadratically (`O(source.len()^2)` or `O(source.len() * replacement.len())`) with no output length limit, causing OOM panics.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-lib/src/regexp.rs:176-207` (`dispatch` for `test`, `execute`, `replace`)
  - `CalcVBA/crates/calcvba-lib/src/regexp.rs:401-411` (`compile` calling `Regex::from_unicode`)
  - `CalcVBA/crates/calcvba-lib/src/regexp.rs:414-450` (`expand_replacement`)

- **Minimal Fix:**
  - Bound regex execution and memory: enforce a maximum output length in `replace` / `expand_replacement` (returning a typed `LibError` such as Error 7 Out of Memory when exceeded), cap `matches` collection count, and either switch non-backreference patterns to a linear-time NFA engine (e.g. `regex-automata`) or add a bounded-step/backtrack-limit execution hook to `regress` (or run with a hard match-step budget returning a typed runtime error).

---

### [MEDIUM] Native AOT Admission Gaps Cause Compiler Panics and O(N) Static Data Blowup (`CalcVBA/crates/calcvba-jit/src/native.rs:210,565-600`, `native_values.rs:1211,1306,1796,2498-2500,2624-2636`)

- **Failure Mechanism:**
  `compile_native_scalars` (`native.rs:169-650`) is designed to pre-screen procedures and return `Err(JitError::Unsupported)` for any unimplemented shape so that lowering in `native_values.rs` can rely on `.unwrap()`/`.expect()`/`unreachable!()`. Five concrete admission gaps violate this contract and trigger compiler panics (or DoS):
  1. **Unchecked `record_slots` map lookup & field indexing (`native.rs:565,570,584,597`):** `RecordGet`, `RecordSet`, `RecordArrayGet`, and `RecordArraySet` directly execute `layout.record_slots[&slot].fields()[*index]`. If `record` is a `Variant` holding a UDT (absent from `record_slots`) or `*index >= fields.len()` (not checked by `verify_program`), `compile_native_scalars` panics instead of returning `Err`.
  2. **`array_record_slots` not checked by `record_descriptor` (`native.rs:210-212` vs `native_values.rs:1630,1693,1796,1873`):** Admission checks `values::record_descriptor(record)` only on `layout.record_slots.values()`, omitting `layout.array_record_slots.values()` (arrays of UDTs) and nested `DynamicArray { element: Record(nested) }` fields. Lowering then panics on `.expect("admitted array record")` / `.expect("admitted record array")` / `.expect("admitted record array field")` when `record_descriptor` returns `Err`.
  3. **Builtin `CallNative` argument kinds unchecked (`native.rs:499-502` vs `native_values.rs:1202-1212`):** Admission accepts any `CalcInst::CallNative { callee: CalcNativeCallee::Builtin(_), .. }` without rejecting `CalcCallArg::Named` or `CalcCallArg::ByValOverride`, which hits `unreachable!("admitted builtin argument")` at `native_values.rs:1211`.
  4. **`validate_declare` missing descriptor length and return-record validation (`native_values.rs:2469-2500` vs `1305-1307,1335,1339`):** `validate_declare` checks `args.len() != descriptor.param_count` but never verifies `descriptor.param_types.len() >= descriptor.param_count` or `descriptor.param_by_ref.len() >= descriptor.param_count`, causing index-out-of-bounds panics on malformed `.oxi`. It also never validates `descriptor.return_record_fields` with `vba_record_layout_for_fields`, allowing `.expect("admitted return record")` at `:1306` to panic.
  5. **O(N) descriptor expansion for UDT fixed arrays (`native_values.rs:2623-2636`):** `record_descriptor` iterates `0..count` for `F::FixedArray`, emitting one 8-byte `(offset, kind)` owner entry per element into static `.rodata`. A UDT containing `a(1 To 10000000) As String` causes 10M iterations and an ~80 MB static descriptor allocation during compilation.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-jit/src/native.rs:210-212,499-502,560-601`
  - `CalcVBA/crates/calcvba-jit/src/native_values.rs:1202-1212,1305-1307,1335-1339,1630,1693,1796,1873,2469-2500,2623-2636`

- **Minimal Fix:**
  - In `native.rs:560-601`, replace `layout.record_slots[&slot].fields()[*index]` with `.get(&slot).and_then(|r| r.fields().get(*index)).ok_or_else(|| problem(func, ...))?`.
  - In `native.rs:210-212`, also validate every `(_, record)` in `layout.array_record_slots.values()` (and any nested `DynamicArray { element: Record(nested) }` checked in `array_field_kind`) with `values::record_descriptor`.
  - In `native.rs:499-502`, reject `CallNative { Builtin, args }` containing `CalcCallArg::Named` or `CalcCallArg::ByValOverride`.
  - In `validate_declare`, verify `descriptor.param_types.len() >= descriptor.param_count`, `descriptor.param_by_ref.len() >= descriptor.param_count`, and `vba_record_layout_for_fields` when `return_record_fields.is_some()`.
  - In `record_descriptor`, enforce an explicit upper bound on `owners.len()` (or encode strided array runs) and return `Err` on overflow.

---

### [MEDIUM] `CalcImage::verify()` / `verify_program()` Structural Verification Gaps on Untrusted `.oxi` Images (`CalcVBA/crates/calcvba-ir/src/image.rs:211-246`, `verify.rs:1364-1370,1779-1794`)

- **Failure Mechanism:**
  `CalcImage::from_bytes` (`image.rs:136-157`) explicitly acts as the trust boundary preventing malformed `.oxi` blobs from panicking VM3 or the JIT. Several IR references escape verification:
  1. `check_record_layout_refs` (`image.rs:211-246`) inspects `RecordLayoutId` only in `program.globals`, `func.locals`, `func.temps`, and `classes[*].fields`. It omits `CalcInst::Box { from, .. }` and `CalcInst::Unbox { to, .. }`, and does not validate `RecordGet`/`RecordSet`/`RecordArrayGet`/`RecordArraySet` field `index` bounds against `program.record_layouts`.
  2. `verify_func` (`verify.rs:1364-1370`) checks `func.param_count <= func.locals.len()`, but does **not** verify that every parameter local `func.locals[0..func.param_count]` has `param.is_some()`. A crafted `.oxi` with `param_count = 1` and `locals[0].param = None` passes `CalcImage::from_bytes` and triggers refusal or panic in downstream consumers that assume parameter metadata exists.
  3. `verify_program` does not check `CalcInst::CallNative { callee: CalcNativeCallee::Declare { descriptor_id, .. } }` against `program.external_calls` (nor `descriptor.param_types.len() == descriptor.param_count` / `param_by_ref.len() == descriptor.param_count`), nor does it bounds-check `CalcTy::Object(ObjClass::Project(ClassId))` / `ObjClass::ComIface(IfaceId)` against `program.classes` / `program.com_interfaces`.
  4. Defense-in-depth note: `calcvba-eval/src/real.rs:235-297` (`fn value`) performs unchecked `stack[held]`, `held -= 1`, `stack[held - 1]`, and `operands.next().expect("an operand per load")` — safe today *only* because `verify_program` calls `real_steps_balance` (`verify.rs:1719`). If `calcvba_eval::real::evaluate` is ever called directly with malformed steps (bypassing `verify_program`), `x87::run` returns `None` and falls through to `general() -> value()`, which panics (or silently returns `0.0` on empty `steps`).

- **Code Reference:**
  - `CalcVBA/crates/calcvba-ir/src/image.rs:160-172,211-246` (`CalcImage::verify`, `check_record_layout_refs`)
  - `CalcVBA/crates/calcvba-ir/src/verify.rs:780-827,1364-1379,1469-1557,1779-1794` (`verify_program`, `verify_func`, `verify_inst_refs`, `verify_inst_places`)
  - `CalcVBA/crates/calcvba-eval/src/real.rs:235-297` (`value`)

- **Minimal Fix:**
  - Extend `check_record_layout_refs` / `verify_program` to validate: (a) `RecordLayoutId` in `Box::from` and `Unbox::to`; (b) `ClassId` and `IfaceId` inside `CalcTy::Object(...)` across all types; (c) `local.param.is_some()` for all `0..func.param_count`; (d) `external_calls` `param_types.len() == param_count` and `param_by_ref.len() == param_count` plus `Declare` `descriptor_id` resolution; and (e) `RecordGet`/`RecordSet`/`RecordArrayGet`/`RecordArraySet` field `index` bounds when the operand has a static `CalcTy::Record(id)`.
  - In `calcvba-eval/src/real.rs:235-297`, guard `held` bounds and `operands.next()` with `Result::Err` instead of panicking.

---

### [MEDIUM] Quadratic `O(N^2)` CPU DoS, Unbounded Header Count, and Silent Length Clamping in `calcvba-dap` Framing (`CalcVBA/crates/calcvba-dap/src/framing.rs:18-58`)

- **Failure Mechanism:**
  1. **Quadratic `O(N^2)` re-parsing (`framing.rs:48-58`):** To work around clients that report `Content-Length` in UTF-16 code units, `read_dap` reads `length` bytes and then loops: on every `serde_json::from_slice` EOF error, it reads **1 single byte** (`input.read_exact(&mut byte)`) and re-parses the **entire** `body` buffer from byte 0. A client sending `Content-Length: 1` followed by a 1 MiB JSON object triggers ~1,000,000 full JSON parses scanning ~500 GB of memory, stalling the DAP reader thread indefinitely.
  2. **Unbounded header count (`framing.rs:18-44`):** Each header line is capped at `MAX_HEADER = 4096` bytes, but there is no cap on the number of header lines before the blank separator line; sending repeated dummy headers loops forever.
  3. **Silent `Content-Length` clamping (`framing.rs:45`):** `let length = length.unwrap_or(0).min(MAX_BODY);` silently clamps a `Content-Length > 64 MiB` to 64 MiB instead of returning `InvalidData`, causing mid-frame truncation and stream desynchronization.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-dap/src/framing.rs:15-59` (`read_dap`)

- **Minimal Fix:**
  - Cap total header count (e.g. `MAX_HEADERS = 64`) and reject `length > MAX_BODY` with `io::ErrorKind::InvalidData` instead of clamping.
  - Replace the byte-by-byte full re-parse loop with a streaming JSON depth/string scanner (tracking brace/bracket depth and string escapes incrementally as bytes arrive, calling `serde_json::from_slice` only once the top-level JSON object closes) and cap the UTF-16 overrun delta (at most `3 * length` extra bytes, since each UTF-16 code unit encodes to at most 3 UTF-8 bytes in BMP / 4 bytes for a surrogate pair of 2 code units).

---

### [MEDIUM] Single-Threaded Blocking Handshake DoS in `calcvba-debug-agent` & Orphaned Child Process on Unauthorized Connection in `calcvba-dap::launch` (`CalcVBA/crates/calcvba-debug-agent/src/transport.rs:245-279`, `calcvba-dap/src/lib.rs:1497-1531`)

- **Failure Mechanism:**
  1. **Blocking handshake DoS (`transport.rs:245-279`):** `Listener::accept_with` runs sequentially on the single listener thread with a 10-second `read_timeout`. Any local process connecting to the loopback port and sending nothing stalls all other attach attempts for 10 seconds per connection (and can loop forever to permanently block the IDE from attaching). There is also no backoff or lockout on repeated invalid tokens.
  2. **Single-accept hijack & child process leak in `launch` (`calcvba-dap/src/lib.rs:1497-1526`):** `Adapter::launch` spawns the debuggee (`self.child = Some(child)`) and then calls `listener.accept()` **once** (`break stream`). If any unrelated local process connects to the ephemeral loopback port before the child connects, `launch` rejects the wrong token (`:1524-1526`) and returns `Err(...)` **without calling `self.end_child()`** and without continuing to wait for the real child, aborting the launch and leaving the spawned child process orphaned.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-debug-agent/src/transport.rs:244-280` (`Listener::accept_with`)
  - `CalcVBA/crates/calcvba-dap/src/lib.rs:1493-1531` (`Adapter::launch`)

- **Minimal Fix:**
  - In `Adapter::launch`, loop `listener.accept()` until the deadline expires: if a connection fails the `hello.token` / `PROTOCOL` check, close that stream and continue accepting; on deadline expiry or fatal error, always call `self.end_child()` before returning `Err`.
  - In `Listener::accept_with`, either use a short handshake timeout (e.g. 2 seconds) with bounded concurrent handshake handling or move to a Unix domain socket / Windows named pipe with OS user-UID enforcement (eliminating cross-user local TCP access altogether).

---

### [LOW] `defer.rs` vs `lowering.rs` Minor Edge-Case Admission & Truncation Gaps (`CalcVBA/crates/calcvba-jit/src/lowering/defer.rs:357,374-386,544-546`, `inline.rs:3078`)

- **Failure Mechanism:**
  `defer::surely_lowers` (`defer.rs:15`) decides which procedures skip upfront JIT lowering in release builds (`!cfg!(debug_assertions) || size > 500` at `lowering.rs:218`) so that image preparation still surfaces every JIT refusal up front. While `defer.rs` is generally well-aligned (and narrower than `lowering.rs` on most arms), three edge-case gaps exist on unverified or extreme IR:
  1. `defer.rs:544-546` admits `CalcInst::RecordGet { dst, index, .. }` without checking `fits(*index)` (`i32::try_from`), unlike `RecordSet` (`:548`) and `RecordArrayGet`/`RecordArraySet` (`:565`). In `inline.rs:3078` (`emit_record_get_to_slot`), `index` is silently truncated via `builder.ins().iconst(types::I32, index as i64)` rather than returning `JitError::unsupported`.
  2. `defer.rs:357` admits `CalcInst::LoadProcRef { dst, proc }` without verifying `proc.0 < self.program.funcs.len()` and `fits(proc.0)`, whereas `lowering.rs:906-918,6000` rejects out-of-range or non-`i32` `proc` indices.
  3. `defer.rs:374-386` admits `CalcInst::Real` without checking `real_steps_balance` (relying on prior `verify_program`), whereas `real.rs:865-867` returns `JitError::unsupported("malformed floating expression")` lazily at first call if unverified IR reaches `JitEngine`.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-jit/src/lowering/defer.rs:357,374-386,544-546`
  - `CalcVBA/crates/calcvba-jit/src/inline.rs:3078` (`emit_record_get_to_slot`)
  - `CalcVBA/crates/calcvba-jit/src/lowering.rs:208-221,904-923`

- **Minimal Fix:**
  - Check `fits(*index)` for `RecordGet` in `defer.rs:544-546` and use `i32::try_from(index)` in `inline.rs:3078`.
  - Check `proc.0 < self.program.funcs.len() && fits(proc.0)` for `LoadProcRef` in `defer.rs:357`.
  - Ensure `JitEngine::compile_image` runs or requires `verify_program` (or check `real_steps_balance` in `defer.rs:374-386`).

---

## Verified Clean Surfaces (Pass 1 Leads Closed)

- **`calcvba-eval/src/real/x87.rs` inline `asm!`:** Verified sound on x86_64. Bounds-checks `at < end`, `operand < last`, and `held < 8` before every load/pop; saves `old` control word via `fnstcw`, sets `0x037F` (all exceptions masked, 64-bit precision), switches rounding mode only around `frndint` and immediately restores `0x037F`; checks IE/ZE/OE (`test al, 0x0D`) before accepting; runs `fninit` on any bailout; and restores `old` via `fnclex` + `fldcw` whenever `old != 0x037F`. Register clobbers cover `eax` and `st(0)..st(7)`, `options(nostack)` is valid (no `nomem` / `preserves_flags`), and all 17 `RealStep` discriminants (`0..=16`) match `calcvba-bundle/src/lib.rs:80-104`.
- **`calcvba-ovba` & `calcvba-office` binary parsers (`#![forbid(unsafe_code)]`):** Every non-test `.unwrap()` flagged in Pass 1 (`cfb.rs:220`, `directory.rs:135,138`, `storage.rs:82,897,968`, `folder.rs:75,101`) is immediately guarded by exact length/presence checks and cannot panic on untrusted input. CFB DIFAT/FAT/mini-FAT/directory traversal (`cfb.rs:140-290,295-365`) enforces sector-count loop bounds and `MAX_DEPTH = 64`; MS-OVBA decompression (`compress.rs:29-107`) enforces `limit`, 4096-byte chunk bounds, and copy distance checks; ZIP extraction (`storage.rs:208`) caps reads with `take(limit + 1)`; and `calcvba-office/src/lib.rs:556-567` (`valid_name`) + `folder.rs:139-145` (`inside`) prevent path traversal on export/import.
- **`calcvba-syntax/src/parser.rs` "16 `expect`" lead from Pass 1:** Confirmed false positive — all 16 non-test occurrences are calls to the parser's own `Parser::expect(SyntaxKind)` helper method (which records a `ParseError`), not `Option::expect`. (The real vulnerability in `parser.rs` is unbounded recursion, reported above.)
- **`calcvba-service/src/listen.rs` Windows Named Pipe (`platform::bind` / `Pipe::transfer`):** Uses `PIPE_REJECT_REMOTE_CLIENTS`, `FILE_FLAG_FIRST_PIPE_INSTANCE`, owner-SID-only SDDL (`D:P(A;;GA;;;<user_sid>)`), client-side `served_by_this_user` verification, and blocking `GetOverlappedResult(..., bWait=1)` before dropping `OVERLAPPED` or buffer references.

---

## Cross-Crate Assumptions (For Pass 3 Verification)

1. **`calcvba-debug-agent/src/session.rs:423-436,2100-2102,2260-2263` (`NestedHost(*mut Session<'static>)`) -> `calcvba-vm3/src/debug.rs` (`debug_execute_nested`, `debug_execute_idle`):**
   - `NestedHost` erases the lifetime of `&mut Session<'p>` to `*mut Session<'static>` and relies on `calcvba-vm3` strictly dropping the `Box<dyn DebugHost<'h> + 'h>` before `debug_execute_nested` / `debug_execute_idle` returns — **including on panic unwind** — and never retaining `host` inside `Vm3` or invoking `NestedHost` concurrently with any other access to `Session`. Pass 3 must verify `run_in_frame` and `debug_execute_idle` in `calcvba-vm3/src/debug.rs` use an RAII drop guard to restore/drop `nested` on all exit/panic paths, and verify no `Session<'p>` method reachable from `NestedHost` leaks `'p`-borrowed data as `'static`.
2. **`calcvba-ir/src/image.rs` (`CalcImage::verify`) -> `calcvba-vm3` & `calcvba-jit`:**
   - Both `calcvba-vm3`, `calcvba-jit` (`defer.rs`, `lowering.rs`, `native.rs`), and `calcvba-eval/src/real.rs` assume every `CalcProgram` reaching execution or compilation has already passed `verify_program` (and `check_record_layout_refs`). Pass 3 must verify whether any public entry point (`JitEngine::compile_image`, `Vm3::link`, `calcvba-comhost`, `calcvba-native-template`) accepts deserialized/packed `CalcProgram` / `CalcImage` values without running `CalcImage::verify()`, and check whether `calcvba-ir/src/packed.rs::from_bytes` callers verify the unpacked IR.
3. **`calcvba-jit/src/lowering.rs:1139,4424` (embedded raw pointers to `CalcProgram` instructions/fields in JIT code) -> `calcvba-jit/src/runtime.rs` / `calcvba-engine`:**
   - `emit_address` (`lowering.rs:1139`) and `emit_new_record_to_slot` (`lowering.rs:4424`) bake raw pointers (`&CalcInst`, `fields.as_ptr()`) directly into Cranelift machine code as `iconst` immediates, assuming the borrowed `&CalcProgram` slices remain pinned at the same memory addresses for the entire lifetime of `CompiledImage` (and any active JIT frames). Pass 3 must verify `CompiledImage` lifetime/drop ordering against `CalcProgram` ownership across `calcvba-jit`, `calcvba-engine`, and `calcvba-host`.
4. **`calcvba-jit/src/lowering.rs:196-221` (deferred JIT lowering) -> `calcvba-jit/src/code.rs` & `calcvba-host` / `calcvba-engine`:**
   - `defer.rs` assumes that any `JitError` returned during lazy first-call compilation is propagated directly as a JIT error and **never** silently falls back to VM3 (per the no-fallback invariant), and that lazy compilation in `code.rs` holds any required locks cleanly without re-entering VBA or racing on concurrent `Waiting::Body` publication.
5. **`calcvba-service/src/listen.rs:111-184` & `calcvba-service/src/run.rs:180-184` -> `calcvba-hal` / `calcvba-skills`:**
   - `calcvba-service` assumes `listen_until_idle` is invoked as a process-wide loop (its detached `accept` thread at `listen.rs:121` is never signalled to exit when `listen_until_idle` returns on `shutdown` or `idle`), and assumes `calcvba-skills::service::reach` + `ServiceConfig` select a private per-user endpoint path on Unix (if `CALCVBA_SERVICE_ENDPOINT` or default path sits in `/tmp`, Finding 2's `bind`+`chmod` TOCTOU is directly exploitable by other local users). Pass 3 should check `tools/calcvba-skills/src/service.rs` for the default Unix socket path and directory permissions.
6. **`calcvba-debug-agent/src/hosted.rs:64-67` (`Options::wake` / `Options::pump`) -> `dna-calc-desktop` / `calcvba-vba-debug` / `calcvba-excel`:**
   - `hosted.rs` invokes the host's `wake` callback from background transport threads (`transport.rs:139,150,155,322`) and invokes `pump` on the owning thread inside a nested debug stop while holding `Vm3` paused. Pass 3 must verify that host `wake` implementations are lock-order-safe against the owning thread and that `pump` re-entry cannot deadlock or mutate state borrowed by the paused VM frame.
