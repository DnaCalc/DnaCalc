# Pass 2 Deep Audit: `DnaCalc` — `calc-value`, `calc-catalogue`, `calc-func`

**Scope:** `DnaCalc/crates/calc-value`, `DnaCalc/crates/calc-catalogue`, `DnaCalc/crates/calc-func` (x87 inline assembly and `excel_numeric` chains, `FILTERXML`, PCRE2-compatible regex engine, value/catalogue invariants, and dynamic-array/text hot paths).  
**Method:** Read-only code inspection of production paths (`#[cfg(test)]` excluded except where verifying gaps). Every finding cites verified `file:line` references and concrete trigger inputs.

---

## Summary of Findings

| Severity | Count | Key Themes |
|---|---:|---|
| **CRITICAL** | 0 | — |
| **HIGH** | 7 | Stack overflows in regex parser & replacement parser, 70 TB OOM in `REGEXREPLACE`, UTF-8 char-boundary panic in `FILTERXML`, 4,800× memory amplification + `O(N^2)` CPU DoS in `FILTERXML`, exponential CPU DoS + `usize` overflow in regex lookbehind width analysis, `usize` overflow in relative group references, 32-bit `usize` overflow bypassing `GRID_LIMIT` on `wasm32` |
| **MEDIUM** | 6 | Uncleared sticky x87 `FPSW` flags across `fldcw` + unguarded `ext_tan` stack underflow, hardware/software `FPREM1` quotient divergence, `ImageValue` `Eq`+`Hash` contract violation, `CalcValue::PartialEq` omitting `Unread`/`GroupCellReference`, `GEOMEAN` violating `calc-value` no-infinity contract, regex backtracking verbs leaking out of positive lookarounds |
| **LOW** | 1 | Panicking slice/empty-input contracts in `excel_exp_compensated` / `excel_geomean` and missing `GENERATED_CELL_LIMIT` check in `WRAPROWS`/`WRAPCOLS` |
| **Total** | **14** | |

---

## Findings

### 1. [HIGH] Unbounded Recursion in Regex Perl Extended Classes (`(?[...])`) Causes Stack Overflow Abort (`DnaCalc/crates/calc-func/src/ported/regex/parse.rs:1176-1210`)

- **Failure Mechanism:**
  `Parser::group` (`parse.rs:1346-1349`) and `Parser::class_body` (`parse.rs:1074-1077`) both increment `self.depth` and reject nesting past `NEST_LIMIT = 250` (`parse.rs:222`). However, `Parser::perl_factor` (`parse.rs:1176-1192`) recurses on both `'!'` (`self.perl_factor(opts)`) and `'('` (`self.perl_union(opts)` -> `perl_intersection` -> `perl_factor`) **without incrementing or checking `self.depth`**.
  - **Trigger:** A single valid worksheet formula whose pattern is under Excel's 32,767 UTF-16 unit limit:
    - `=REGEXTEST("a", "(?[" & REPT("!", 30000) & "[a]])")`
    - `=REGEXTEST("a", "(?[" & REPT("(", 15000) & "[a]" & REPT(")", 15000) & "])")`
  - **Impact:** `Parser::group` enters at `depth = 1`, then `perl_factor` recurses 15,000–30,000 frames deep on the native or WASM call stack, causing an unrecoverable stack overflow abort (`SIGSEGV` / Windows stack overflow / WASM trap). Even moderate depths that survive `parse` subsequently recurse without a depth guard in `size::Expression::node` (`size.rs:680-703`), `Set::matches` (`class.rs:208-235`), `Set::lists` (`class.rs:238-245`), and `Drop` for `Box<Set>`.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/ported/regex/parse.rs:1176-1192` (`Parser::perl_factor`)
  - `DnaCalc/crates/calc-func/src/ported/regex/size.rs:680-703` (`Expression::node`)
  - `DnaCalc/crates/calc-func/src/ported/regex/class.rs:208-245` (`Set::operand_matches`, `Set::matches`, `Set::lists`)
- **Minimal Fix:**
  Increment and check `self.depth` against `NEST_LIMIT` around both recursive branches in `Parser::perl_factor`:
  ```rust
  Some('!') | Some('(') => {
      self.depth += 1;
      if self.depth > NEST_LIMIT {
          return Err(Invalid);
      }
      let result = if self.eat('!') {
          let inner = self.perl_factor(opts)?;
          Ok(Set {
              bracketed: true,
              negated: true,
              operands: vec![vec![Item::Nested(Box::new(inner))]],
              op: SetOp::Union,
              caseless: opts.caseless(),
              extended: true,
          })
      } else {
          self.i += 1;
          let inner = self.perl_union(opts)?;
          self.skip_perl_space();
          if !self.eat(')') {
              Err(Invalid)
          } else {
              Ok(inner)
          }
      };
      self.depth -= 1;
      result
  }
  ```

---

### 2. [HIGH] Uncapped Output Allocation (Up to ~70 TB) and Unbounded Recursion in `REGEXREPLACE` (`DnaCalc/crates/calc-func/src/ported/regex/replace.rs:78-179, 440-503`; `DnaCalc/crates/calc-func/src/catalogue/text_format.rs:1111-1118`)

- **Failure Mechanism:**
  1. **Unbounded OOM allocation:** `substitute` (`replace.rs:488-503`) explicitly enforces no output length cap (`/// there is no length cap`) and pushes every expanded character into `out: Vec<char>`, which `regexreplace` (`text_format.rs:1114-1115`) then copies into a `String` and `Vec<u16>`.
     - **Single-call trigger:** `=REGEXREPLACE(REPT("a", 32767), "a", REPT("$_", 16383))` (all three arguments are valid Excel strings `<= 32,767` UTF-16 units). Each of the 32,767 matches expands `16,383` copies of the 32,767-char subject (`$_`), attempting to push `~1.76 × 10^13` `char`s (**~70 TB**) into `out`. Even without `$_`, `=REGEXREPLACE(REPT("a", 32767), "a", REPT("x", 32767))` allocates `>4.29 GB`.
     - **Chained-formula trigger:** Because `regexreplace` returns an uncapped `ExcelText`, nested calls like `=REGEXREPLACE(REGEXREPLACE("a","a",REPT("a",1000)),"a",REPT("a",1000))` amplify string length multiplicatively per nesting level (`1000^k`) and can feed arbitrarily large strings into downstream functions (`FILTERXML`, `REGEXTEST`, etc.).
  2. **Unbounded recursion:** `Reader::pieces` (`replace.rs:78-92`) and `Reader::dollar` (`replace.rs:158-171`) mutually recurse on `${n:-...}` / `${n:+...:...}` with no depth counter, and `Context::expand` (`replace.rs:440-462`) recurses on `Piece::Choice`.
     - **Trigger:** `=REGEXREPLACE("a", "(a)", REPT("${1:-", 5000) & "x" & REPT("}", 5000))` (30,001 chars) recurses 5,000 mutual frames deep -> native/WASM stack overflow abort.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/ported/regex/replace.rs:78-92, 158-171` (`Reader::pieces`, `Reader::dollar`)
  - `DnaCalc/crates/calc-func/src/ported/regex/replace.rs:440-503` (`Context::expand`, `substitute`)
  - `DnaCalc/crates/calc-func/src/catalogue/text_format.rs:1111-1118` (`regexreplace`)
- **Minimal Fix:**
  - Add a `depth: usize` field to `Reader` capped at `NEST_LIMIT` (returning `Err(BadReplacement)` when exceeded).
  - Add an explicit output-length ceiling in `substitute` / `Forcing::push` (analogous to `GENERATED_CELL_LIMIT` / `GRID_LIMIT`; return a distinct `SubstituteError::TooLarge` mapped to `site.not_modelled(None)` rather than panicking on OOM, while keeping Excel's measured lengths like 40,000 chars well within the budget).

---

### 3. [HIGH] UTF-8 Char-Boundary Panic in `FILTERXML` Start-Tag Scanner on Untrusted XML (`DnaCalc/crates/calc-func/src/catalogue/text_format.rs:1538-1563`)

- **Failure Mechanism:**
  `filterxml_tag` (`text_format.rs:1529-1574`) pre-scans XML start tags before `sxd_document::parser::parse` runs. At lines 1541–1542:
  ```rust
  let quote = quoted.chars().next()?;
  let close = quoted[1..].find(quote)? + 1;
  ```
  It never verifies that `quote` is ASCII `'\''` or `'"'`. If the first character after `=` (ignoring XML whitespace) is any multi-byte UTF-8 character (`quote.len_utf8() > 1`), `quoted[1..]` slices into the middle of that UTF-8 character and **immediately panics** (`byte index 1 is not a char boundary`). Lines 1545 (`&quoted[1..close]`), 1561 (`&after[..=close]`), and 1563 (`&quoted[close + 1..]`) share the same 1-byte assumption.
  - **Trigger:** `=FILTERXML("<a b=é>", "//a")` (7-byte untrusted XML string).
  - **Impact:** Deterministic panic crashing the calculation thread/process or WASM module on any workbook containing a malformed tag with a non-ASCII character after `=`.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/catalogue/text_format.rs:1538-1563` (`filterxml_tag`)
- **Minimal Fix:**
  Validate that `quote` is an XML quote delimiter before slicing:
  ```rust
  let quote = quoted.chars().next().filter(|&c| matches!(c, '\'' | '"'))?;
  ```

---

### 4. [HIGH] `FILTERXML` ~4,800× Memory Amplification, `O(N^2)` Marker Scan, and Unbounded Third-Party XML/XPath Nesting (`DnaCalc/crates/calc-func/src/catalogue/text_format.rs:1374-1439, 1702-1739`)

- **Failure Mechanism:**
  1. **Quadratic marker construction (`text_format.rs:1374-1377`):**
     ```rust
     let mut marker = String::from("\u{e000}\u{e000}");
     while xml.contains(&marker) {
         marker.push('\u{e000}');
     }
     ```
     For a single 32,767-char cell containing `'\u{e000}'` repeated 32,767 times (98,301 UTF-8 bytes), this runs 32,766 substring scans (`~1.6 GB` scanned per evaluation).
  2. **~4,800× memory amplification (`text_format.rs:1378-1380, 1704-1706, 1730-1733`):**
     `filterxml_mark_text_sources` prepends `reference_marker` before every text run containing `'&'` and inserts `cdata_marker` into every `<![CDATA[...]]>`. For `xml = "<!--" + "\u{e000}".repeat(16000) + "-->" + "<a/>&".repeat(3200)` (~32,007 UTF-16 units, a single valid cell string), `marker` grows to 16,001 `'\u{e000}'` chars (**48,003 bytes**) and is copied 3,200 times into `output` -> **~153.6 MB allocated from a 32 KB input** (and amplified further if array-lifted or fed from `REGEXREPLACE`, causing OOM on `wasm32`).
  3. **Missing nesting depth / complexity guards before `sxd_document` and `sxd_xpath` (`text_format.rs:1381-1382, 1417-1439`):**
     Unlike `calc-xml` (which enforces `max_depth = 256` and rejects `<!DOCTYPE`), `filterxml` passes untrusted cell strings straight to `sxd_document::parser::parse(&xml)` and `sxd_xpath::Factory::new().build(&path)` / `evaluate(...)` with zero tag-depth or XPath-nesting bounds. A single 32,760-char cell `"<a>".repeat(4680) + &"</a>".repeat(4680)` or `"(".repeat(10000) + "1" + &")".repeat(10000)` drives thousands of recursive-descent frames in `sxd-document 0.3.2` / `sxd-xpath 0.4.2`, risking stack overflow on 1 MB Windows/WASM stacks.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/catalogue/text_format.rs:1374-1439` (`filterxml`)
  - `DnaCalc/crates/calc-func/src/catalogue/text_format.rs:1702-1739` (`filterxml_mark_text_sources`)
- **Minimal Fix:**
  - Choose a short, fixed-width unique marker in `O(N)` time (e.g., a 6-character PUA tag `\u{e000}<base32>\u{e001}` picked by testing against a hash set of 6-char substrings starting with `\u{e000}` — guaranteed `<= 18` UTF-8 bytes for any string up to `10^8` chars), eliminating both `O(N^2)` CPU and 4,800× memory amplification.
  - Track XML element nesting depth during `filterxml_mark_text_sources` (returning `site.not_modelled(Some(0))` past a safe limit such as 256) and bound XPath parenthesis/bracket nesting depth before calling `sxd_xpath::Factory::new().build`.

---

### 5. [HIGH] Unchecked `usize` Addition Overflow and Exponential Time DoS in Regex `width()` / `group_width()` (`DnaCalc/crates/calc-func/src/ported/regex/compile.rs:566-647`; `size.rs:161`)

- **Failure Mechanism:**
  1. **Unchecked `usize` addition overflow (`compile.rs:583`):**
     `width()` uses `saturating_mul` in `Node::Repeat` (`compile.rs:601,604`), allowing nested repeats to reach `(usize::MAX, Some(usize::MAX))`, but `Node::Seq` (`compile.rs:583`) uses **unchecked `+`**:
     ```rust
     total = (total.0 + low, total.1.zip(high).map(|(a, b)| a + b));
     ```
     Because `size::pattern` (`size.rs:161`) calls `width(self.root, branch, 0)` on lookbehinds **before** `parse_regex_pattern` checks `size::LIMIT`, the 38-byte formula `=REGEXTEST("a", "(?<=(?:(?:a{65535}){65535}){65535}a)")` computes `usize::MAX + 1`:
     - **Debug builds:** Immediate arithmetic overflow **panic**.
     - **Release builds:** Wraps modulo `2^64` (or `2^32` on `wasm32`) to `(0, Some(0))`, silently bypassing `FIXED_LOOKBEHIND_LIMIT = 65_535` and `LOOKBEHIND_LIMIT = 255` (and if constructed via subroutine calls below `size::LIMIT`, passes `size::LIMIT` as well).
  2. **Unmemoized exponential CPU DoS (`compile.rs:622, 637-647`):**
     `group_width` scans the AST via `find_groups` and recursively calls `width()` on the target capture body with **no memoization and no work budget**. `depth > 1000` (`compile.rs:567`) only bounds tree depth, not DAG fan-out.
     - **Trigger:** `=REGEXTEST("a", "(a)((?1)(?1))((?2)(?2))...((?35)(?35))(?<=(?35))")` (~420 characters, nesting depth 2, `width` depth 36 `<< 1000`, compiled size `<< 65,536`). Also reachable without a lookbehind via `Compiler::can_be_empty` (`compile.rs:468`) on `"(a)((?1)(?1))...((?35)(?35))((?35))*"`.
     - **Impact:** Executes `2^35` (>34 billion) calls to `find_groups` + `width`, permanently hanging the calculation thread (CPU DoS) before VM `STEP_BUDGET` ever starts.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/ported/regex/compile.rs:467-469, 491, 566-647` (`can_be_empty`, `look`, `width`, `group_width`, `find_groups`)
  - `DnaCalc/crates/calc-func/src/ported/regex/size.rs:161` (`Sizer::look`)
- **Minimal Fix:**
  - Replace `total.0 + low` and `a + b` at `compile.rs:583` with `total.0.saturating_add(low)` and `a.saturating_add(b)`.
  - Pre-index capture bodies once and memoize `group_width` in a `Vec<MemoState>` (`Unvisited | Visiting | Done(Result<(usize, Option<usize>), PatternError>)`) passed through `width`, so cycle detection and DAG width resolution both run in `O(|AST|)` time.

---

### 6. [HIGH] Integer Overflow in Regex Relative Group Reference (`Parser::group_number`) Panics in Debug and Miscompiles in Release (`DnaCalc/crates/calc-func/src/ported/regex/parse.rs:693-708`)

- **Failure Mechanism:**
  In `Parser::group_number` (`parse.rs:678-710`):
  ```rust
  let n: usize = text.parse().map_err(|_| Invalid)?;
  self.i = end;
  let group = match sign {
      None => n,
      Some(_) if n == 0 => return Err(Invalid),
      Some(1) => self.groups + n,
      ...
  };
  if group > 65_535 {
      return Err(Invalid);
  }
  ```
  `n` is parsed as an unbounded `usize` and added to `self.groups` **before** checking `> 65_535`.
  - **Trigger:** `=REGEXTEST("a", "(a)(?+18446744073709551615)")` (64-bit) or `=REGEXTEST("a", "(a)(?+4294967295)")` (`wasm32`).
  - **Impact:**
    - **Debug builds:** Immediate panic (`attempt to add with overflow`).
    - **Release builds:** `1usize.wrapping_add(usize::MAX)` wraps to `0`, passes `group <= 65_535`, and silently compiles `(?+18446744073709551615)` as whole-pattern recursion `(?R)` instead of `#VALUE!`. With two prior groups, `"(a)(a)(?+18446744073709551615)"` or `"(a)(a)\\g{+18446744073709551615}"` wraps to `1` and silently calls/backreferences group 1.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/ported/regex/parse.rs:692-709` (`Parser::group_number`)
- **Minimal Fix:**
  Use checked arithmetic:
  ```rust
  Some(1) => self.groups.checked_add(n).ok_or(Invalid)?,
  ```

---

### 7. [HIGH] 32-Bit `usize` Multiplication Overflow in `GRID_LIMIT` Guards Causes Limit Bypass and Out-of-Bounds Panic on `wasm32` (`DnaCalc/crates/calc-func/src/catalogue/arrays.rs:328-337`; `DnaCalc/crates/calc-func/src/catalogue/kit.rs:729-735`)

- **Failure Mechanism:**
  Both `arrays::chosen_cells` (`arrays.rs:328`) and `kit::used_rows_grid` (`kit.rs:729`) guard array allocation against `GRID_LIMIT` by multiplying two `usize` dimensions **before** casting to `u64`:
  ```rust
  // arrays.rs:328-331
  if (rows.len() * cols.len()) as u64 > kit::GRID_LIMIT {
      return Err(site.not_modelled(Some(0)));
  }
  let mut cells = vec![CalcValue::empty(); rows.len() * cols.len()];

  // kit.rs:729-732
  if (rows * cols) as u64 > GRID_LIMIT {
      return Err(site.not_modelled(Some(index)));
  }
  let mut cells = vec![CalcValue::empty(); rows * cols];
  ```
  - **Trigger (on 32-bit `wasm32` / `x86` targets):**
    - `=FILTER(A:XFD, A:A=A:A)` (where `A:A` is `1_048_576 × 1 <= GRID_LIMIT`, so `include` succeeds and `chosen_cells` receives `rows.len() = 1_048_576 = 2^20`, `cols.len() = 16_384 = 2^14`), or any caller of `used_rows_grid` on `A:XFD` when row `1_048_576` is non-empty.
  - **Impact:** On 32-bit `usize`, `2^20 * 2^14 = 2^34` overflows `u32` before `as u64`. In debug builds this panics immediately; in release `wasm32` builds it **wraps to `0`**, bypassing `GRID_LIMIT` and allocating `cells` of length `0`. Writing the first non-empty cell at `arrays.rs:337` (`cells[row * cols.len() + col] = ...`) or `kit.rs:734` (`cells[row * cols + column] = ...`) then **panics out-of-bounds**, crashing the browser WASM runtime. (Similarly, `rows = 524_288`, `cols = 8_193` wraps to `524_288 <= GRID_LIMIT` and panics on cell write.)
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/catalogue/arrays.rs:328-337` (`chosen_cells`)
  - `DnaCalc/crates/calc-func/src/catalogue/kit.rs:728-735` (`used_rows_grid`)
- **Minimal Fix:**
  Widen operands to `u64` before multiplying (matching `GridArea::cell_count` in `calc-value/src/grid.rs:180`):
  ```rust
  let total = (rows as u64) * (cols as u64);
  if total > GRID_LIMIT {
      return Err(site.not_modelled(Some(index)));
  }
  let mut cells = vec![CalcValue::empty(); total as usize];
  ```
  (And identically for `(rows.len() as u64) * (cols.len() as u64)` in `chosen_cells`.)

---

### 8. [MEDIUM] x87 Inline Assembly Restores Caller CW Without Clearing Newly Raised Sticky `FPSW` Flags, and `ext_tan` Can Underflow x87 Stack (`DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs:37-621`)

- **Failure Mechanism:**
  1. **Sticky `FPSW` flags leaked across `fldcw` (all 18 `fnstcw`/`fldcw` blocks in `x87.rs`):** Every inline-assembly routine saves the caller's x87 control word (`fnstcw`), loads `CW_CORE` (`0x133F`, masking all 6 x87 exceptions), executes x87 operations (which latch sticky flags such as `#P` inexact, `#Z` zero-divide, `#I` invalid, `#O` overflow, `#U` underflow in `FPSW`), and restores the caller's control word via `fldcw word ptr [{save}]` **without clearing newly set `FPSW` bits**. On x86/x86_64, `fldcw` is a waiting instruction: if a native embedder (C/C++/COM/XLL/Delphi host calling DNA Calc's C libraries) enters with any x87 exception unmasked, call #1 leaves the sticky flag set under the restored unmasked CW, and the next waiting x87 instruction (including call #2's entry `fldcw`) triggers hardware `#MF` (`SIGFPE` / `STATUS_FLOAT_*`). Additionally, `x87::raw::ext_from_f64` (`x87.rs:254-260`) executes `fld qword` without masking `#D`/`#I` at all (trapping on subnormal/sNaN under an unmasked host CW), and `x87::raw::*` loads arbitrary `cw: u16` without forcing exception-mask bits `0x003F`.
  2. **Unguarded x87 stack underflow in `x87::raw::ext_tan` (`x87.rs:394-415`):** `ext_tan` is a safe `pub fn` inside `x87::raw` that unconditionally executes `fptan; fstp st(0); fstp tbyte ptr [{out}]`. Per Intel SDM Vol. 2A, for finite `|x| >= 2^63`, `fptan` sets `C2 = 1`, leaves `ST(0)` unchanged, and **does not push `1.0`**. The second `fstp` then pops an empty register, triggering x87 stack underflow (`#IS`/`SF=1`) and leaving the x87 `TOP` pointer shifted by `+1` (corrupting FPU stack state for subsequent code). Current production callers (`sincos_with`, `tan_with`) avoid this only because they reduce via `prem1_quo` first.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs:37-52, 71-81, 94-213, 250-263, 272-622`
  - `DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs:394-415` (`raw::ext_tan`)
- **Minimal Fix:**
  - In `ext_tan`, check `C2` (`fnstsw ax; test ah, 4; jnz 2f; fstp st(0); 2: fstp tbyte ptr [{out}]`) so `ext_tan` never underflows the x87 stack regardless of operand magnitude.
  - Force exception-mask bits (`cw | 0x003F`) in `x87::raw`, clear newly raised x87 flags (`fnclex`) before restoring an unmasked caller CW (or preserve/restore FPU environment at the C-library/FFI entry boundary), and guard `ext_from_f64` when loading subnormals/NaNs.

---

### 9. [MEDIUM] Hardware vs. Software `FPREM1` Quotient Divergence for `|x| >= 2^64` and Eager Evaluation Before `CIRCULAR_TRIG` Limit (`DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs:574-593`; `soft87.rs:24-25, 637-649`; `catalogue/math.rs:23-31`)

- **Failure Mechanism:**
  1. `x87::raw::ext_prem1_quo` (`x87.rs:574-593`) loops `fprem1` until `C2 == 0` and returns the low 3 quotient bits (`C0, C3, C1`) of the **last partial reduction step**. When `exp(x) - exp(pi/2) >= 64` (i.e. `|x| >= 2^64`), earlier partial steps shift the modulus by `exp_diff - N` where `N <= 63`, which can alter bit 1 (`Q1`) of the full quotient without the last step knowing it. `soft87::ext_prem1_quo` (`soft87.rs:637-649`) instead computes the true `|Q| mod 8` of the entire quotient (noted at `soft87.rs:24-25`). Because `sincos_with` (`excel_numeric/mod.rs:545`) computes quadrant `k = (q + cos) & 3` using `Q1`, `excel_sin`/`excel_cos` can return **opposite signs** between `Hard`/`Hybrid*` (x86) and `Soft*` (`wasm32`/ARM/`soft-x87`) for `|x| >= 2^64`.
  2. Furthermore, `catalogue/math.rs:30` (`raw`) and `ported/real_policy.rs:189` (`ExcelRealPolicy::wrap`) call `policy.publish(x, kernel(x))`, which evaluates **`kernel(x)` before `policy.check_arg(x)` rejects `|x| >= 2^27`**! Thus `=SIN(1E+308)` runs the entire 1,023-step `soft87::ext_prem1_quo` loop (on `wasm32`) or hardware `fprem1` loop before discarding the result as `#NUM!`.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs:574-593` (`raw::ext_prem1_quo`)
  - `DnaCalc/crates/calc-func/src/ported/excel_numeric/soft87.rs:24-25, 637-649` (`ext_prem1_quo`)
  - `DnaCalc/crates/calc-func/src/ported/excel_numeric/mod.rs:537-558` (`sincos_with`)
  - `DnaCalc/crates/calc-func/src/catalogue/math.rs:23-31` (`raw`)
  - `DnaCalc/crates/calc-func/src/ported/real_policy.rs:185-190` (`ExcelRealPolicy::wrap`)
- **Minimal Fix:**
  In `catalogue/math.rs:30` and `real_policy.rs:189`, run `policy.check_arg(x)?` **before** invoking `kernel(x)`:
  ```rust
  policy.check_arg(x).map_err(Exit::Error)?;
  out(site, policy.publish(x, kernel(x)))
  ```
  And ensure `excel_sin`/`excel_cos`/`excel_tan` document or enforce the `|x| < 2^63` domain (or emulate partial-step quotient bits in `soft87::ext_prem1_quo` if unguarded `|x| >= 2^64` callers are ever added).

---

### 10. [MEDIUM] `ImageValue` Violates Rust's `Eq` and `Hash` Trait Contracts (`DnaCalc/crates/calc-value/src/value.rs:716-746`)

- **Failure Mechanism:**
  `ImageValue` (`value.rs:716-746`) holds `pub height: Option<f64>` and `pub width: Option<f64>`, derives `PartialEq` (which uses IEEE `f64::eq`), manually asserts `impl Eq for ImageValue {}`, and manually implements `Hash` via `f64::to_bits`:
  1. **`-0.0` vs `+0.0` breaks `a == b => hash(a) == hash(b)`:** Two `ImageValue` instances with `height: Some(-0.0)` and `height: Some(0.0)` compare equal under `PartialEq` (`-0.0 == 0.0`), but hash differently (`0x8000_0000_0000_0000 != 0x0000_0000_0000_0000`), silently breaking `HashMap`/`HashSet` lookups.
  2. **`NaN` breaks `Eq` reflexivity (`a == a`):** Because `height` and `width` are public `Option<f64>` fields with no finiteness guard, an `ImageValue` with `Some(f64::NAN)` evaluates `img == img` as `false` despite implementing `Eq`.
- **Code Reference:**
  - `DnaCalc/crates/calc-value/src/value.rs:716-746` (`ImageValue`, `PartialEq`, `Eq`, `Hash`)
- **Minimal Fix:**
  Replace `#[derive(PartialEq)]` on `ImageValue` with a manual `PartialEq` using the same canonicalized bit key as `Hash`:
  ```rust
  fn canonical_f64_bits(v: f64) -> u64 {
      if v == 0.0 {
          0.0_f64.to_bits()
      } else if v.is_nan() {
          f64::NAN.to_bits()
      } else {
          v.to_bits()
      }
  }
  ```
  Use `canonical_f64_bits` for `height` and `width` in both `PartialEq` and `Hash`.

---

### 11. [MEDIUM] `PartialEq for CalcValue` Omits `GroupCellReference` and `Unread` Metadata (`DnaCalc/crates/calc-value/src/value.rs:864-877`)

- **Failure Mechanism:**
  The comment directly above `impl PartialEq for CalcValue` (`value.rs:860-863`) specifies: *"`PartialEq for CalcValue` is structural equality over every qualification the value carries... A qualification it left out would make two different values equal"*. However, `PartialEq::eq` (`value.rs:864-877`) checks only `ExcelOverflow`, `Callable`, `Image`, `Cube`, and `SheetNamedReference` — omitting `ValueMetadata::GroupCellReference` and `ValueMetadata::Unread(CellKey, Option<Arc<dyn Any + Send + Sync>>)` (both of which *are* distinguished by `representation_eq` at `value.rs:1241-1269`).
  - **Impact:**
    - `CalcValue::unread(cell_a) == CalcValue::error(WorksheetErrorCode::Calc)` returns **`true`**, silently conflating a deferred-read sentinel with an actual `#CALC!` worksheet error.
    - `CalcValue::unread(cell_a) == CalcValue::unread(cell_b)` returns **`true`** for completely different cells or work closures.
    - `CalcValue::group_cell_reference(r) == CalcValue::reference(r)` returns **`true`**, even though `CalcArray::holds_references` and implicit-intersection rules treat them differently.
- **Code Reference:**
  - `DnaCalc/crates/calc-value/src/value.rs:798-807` (`ValueMetadata`)
  - `DnaCalc/crates/calc-value/src/value.rs:860-877` (`PartialEq for CalcValue`)
  - `DnaCalc/crates/calc-value/src/value.rs:1239-1278` (`CalcValue::representation_eq`)
- **Minimal Fix:**
  Add `self.is_group_cell_reference() == other.is_group_cell_reference()`, `self.unread_cell() == other.unread_cell()`, and `unread_work` pointer equality (matching `representation_eq` lines 1260–1267) to `PartialEq::eq`.

---

### 12. [MEDIUM] `GEOMEAN` Publishes `CalcValue::number(f64::INFINITY)`, Violating `calc-value/CONTRACT.md` (`DnaCalc/crates/calc-func/src/catalogue/statistics.rs:406-410`)

- **Failure Mechanism:**
  `DnaCalc/crates/calc-value/CONTRACT.md:19-23` establishes a core workspace invariant:
  > *"a number is a finite binary64 ... NaN appears only as the qualified Excel overflow number (`excel_overflow_number`); **infinities never.**"*

  `CalcValue::number` (`calc-value/src/value.rs:889-891`) does not enforce finiteness, and `GEOMEAN` (`crates/calc-func/src/catalogue/statistics.rs:408`) is the **only** production site in the workspace that constructs an infinite `CalcValue::Number`:
  ```rust
  match k::excel_numeric::excel_geomean(&values) {
      None => fail(WorksheetErrorCode::Num),
      Some(root) if root.is_infinite() => Ok(CalcValue::number(root)),
      Some(root) => out_with_subnormal(s, Ok(root)),
  }
  ```
  - **Trigger:** `=GEOMEAN(...)` over 1,061 values of `0.25`, one `0.5`, and 38 ones (documented right above line 404).
  - **Impact:** An unqualified `CoreValue::Number(f64::INFINITY)` escapes into cells, downstream formulas, XLSX/XLSB serializers, `calc-verdict`, and JSON wire payloads (where JSON has no `Infinity` representation and `serde_json` serializes it as `null` or errors), violating every downstream crate's contract assumption that unqualified numbers are finite.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/catalogue/statistics.rs:400-410` (`GEOMEAN`)
  - `DnaCalc/crates/calc-value/CONTRACT.md:19-23`
  - `DnaCalc/crates/calc-value/src/value.rs:889-891` (`CalcValue::number`)
- **Minimal Fix:**
  If preserving Excel's `GEOMEAN` `+inf` cell value is required, qualify it explicitly (analogous to `CalcValue::excel_overflow_number`) and update `calc-value/CONTRACT.md` plus downstream serializers (`calc-doc`, JSON/wire codecs, `calc-verdict`) to handle it explicitly; otherwise route through `out_with_subnormal` (which maps non-finite to `#NUM!`) and enforce finiteness on `CalcValue::number` with `debug_assert!(value.is_finite())`.

---

### 13. [MEDIUM] Regex Backtracking Verbs (`(*PRUNE)`, `(*SKIP)`, `(*COMMIT)`) Inside Positive Lookarounds Leak Out of the Assertion (`DnaCalc/crates/calc-func/src/ported/regex/vm.rs:989-1023`)

- **Failure Mechanism:**
  In `Vm::verb` (`vm.rs:993-1016`), the loop over enclosing `self.contexts` handles `Context::Look(at)` **only** when `negate == true` or `cond_else.is_some()`. When a backtracking verb is backtracked onto inside a plain positive lookaround (`(?=...)`, `(?<=...)`, or `(*scs:...)`), both `negate` is `false` and `cond_else` is `None`. The loop finishes without matching and falls through to lines 1017–1022, returning `Flow::Done(Outcome::Commit | Prune | Skip)` for the **entire** match attempt instead of merely failing the lookaround.
  - **Trigger:**
    - `=REGEXTEST("a", "(?=a(*PRUNE)b)a|a")` -> returns `FALSE` instead of `TRUE` (the `|a` branch is skipped).
    - `=REGEXTEST("xa", "(?=x(*COMMIT)b)x|a")` -> returns `FALSE` instead of `TRUE` (`(*COMMIT)` aborts all later start positions).
  - **Impact:** Violates PCRE2 semantics ("Backtracking verbs in assertions", explicitly referenced in `vm.rs:3-4`) and produces wrong worksheet answers whenever a positive lookaround contains `(*PRUNE)`, `(*SKIP)`, or `(*COMMIT)`.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/ported/regex/vm.rs:989-1023` (`Vm::verb`)
- **Minimal Fix:**
  Terminate the verb at the innermost positive lookaround by unwinding it and failing only the assertion:
  ```rust
  Context::Look(at) => {
      let (negate, _, cond_else, end, saved) = self.look_frame(at);
      self.unwind_to(at);
      if negate {
          return Flow::Resume(end, saved);
      }
      if let Some(no) = cond_else {
          return Flow::Resume(no, saved);
      }
      return Flow::Fail;
  }
  ```

---

### 14. [LOW] Panicking Internal Slice Contracts in `x87_chains.rs` and Missing `GENERATED_CELL_LIMIT` Check in `WRAPROWS`/`WRAPCOLS` (`DnaCalc/crates/calc-func/src/ported/excel_numeric/x87_chains.rs:123-136, 752-766`; `DnaCalc/crates/calc-func/src/ported/dynamic_array_reshape_family.rs:574-607`)

- **Failure Mechanism:**
  1. `excel_exp_compensated(start: f64, terms: &[f64])` (`x87_chains.rs:100, 123-136`) takes a dynamically sized slice `&[f64]`, allocates a fixed `[1.0_f64; 2]`, and slices `&factors[..terms.len()]` at line 132 — panicking with index-out-of-bounds if any caller supplies more than 2 terms (unlike `excel_exp_of_sum` at line 204, which enforces `&[f64; 3]` at compile time).
  2. `excel_geomean(values: &[f64])` (`x87_chains.rs:748, 765-766`) divides `exponent / count` with `count = values.len() as i64`, panicking on division by zero if passed an empty slice without a caller guard.
  3. `eval_wraprows_prepared` (`dynamic_array_reshape_family.rs:574-576`) and `eval_wrapcols_prepared` (`599-601`) do not call `check_generated_shape(rows, cols)?`. While `SEQUENCE`, `EXPAND`, `HSTACK`, `CHOOSECOLS`, and `CHOOSEROWS` all enforce `GENERATED_CELL_LIMIT = 1 << 20`, `=WRAPROWS(SEQUENCE(1048576), 524289)` pads to `2 × 524_289 = 1_048_578` cells (and up to `~2×` `GENERATED_CELL_LIMIT` for `wrap_count = 524_289` on a 1,048,576-element vector), bypassing the `wasm32` OOM cap.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/ported/excel_numeric/x87_chains.rs:100-136, 748-781`
  - `DnaCalc/crates/calc-func/src/ported/dynamic_array_reshape_family.rs:574-608`
- **Minimal Fix:**
  - Change `excel_exp_compensated` to take `terms: &[f64; 2]` (matching all current callers).
  - Add `if values.is_empty() { return None; }` at the start of `geomean`.
  - Add `check_generated_shape(rows, cols)?;` before allocating in `eval_wraprows_prepared` and `eval_wrapcols_prepared`.

---

## Cross-Crate Assumptions (for Pass 3 Verification)

1. **Per-thread `NumericMode` (`ANSWERING` TLS) across parallel recalc workers:** `calc-func/src/call.rs:944,1044` installs `AnsweringAs::mode(services.numeric_mode())` into thread-local `ANSWERING` (`excel_numeric/mod.rs:262`) for each `invoke`/`invoke_slice`. Pass 3 must verify that `calc-engine` (including parallel `std::thread::scope` recalc workers) always passes the workbook's `NumericMode` through `EvalServices` and that no downstream crate calls `calc-func` numeric helpers outside `invoke`/`invoke_slice` without installing `AnsweringAs`.
2. **Thread-local `USAGE` (`Running`) re-entrancy with `CallableInvoker` (`LAMBDA`) and panics:** `call.rs:945,1045` tracks `ContextFacility` usage in thread-local storage across `invoke`/`invoke_slice`. Pass 3 should verify re-entrant `LAMBDA` evaluation (`calc-fml`) and error/panic unwinding never corrupt or leak `Running` state.
3. **Host x87 FPU masked-exception ABI contract:** `excel_numeric/x87.rs` assumes calling threads enter with x87 exceptions masked and do not subsequently execute waiting x87 instructions under unmasked exceptions. Pass 3 should check FFI/COM/XLL/C-library entry boundaries (`calc-com-host`, `calc-xll-shim`, C bindings) to see whether external hosts (e.g., Delphi, C++ with `_controlfp`) can invoke `calc-func` with unmasked x87 exceptions.
4. **Infinite, overflow-NaN, `Unread`, and `GroupCellReference` `CalcValue` handling in downstream crates:** `statistics.rs:408` (`GEOMEAN`) produces `CalcValue::number(f64::INFINITY)` in contradiction of `calc-value/CONTRACT.md:23`; `CalcValue::excel_overflow_number` produces qualified `NaN`; and `CalcValue::unread` / `group_cell_reference` carry `ValueMetadata` ignored by `PartialEq`. Pass 3 must verify how `calc-engine`, `calc-doc-model`, `calc-doc`, `calc-verdict`, and wire/JSON codecs handle `f64::INFINITY`, overflow `NaN`, `Unread`, and `GroupCellReference`.
5. **Uncapped `ExcelText` propagation across `calc-fml` / `calc-engine`:** `REGEXREPLACE` (`text_format.rs:1112-1116`) can return `ExcelText` values far exceeding `EXCEL_TEXT_MAX_UTF16_CODE_UNITS` (32,767). Pass 3 must verify whether `calc-engine`/`calc-doc` truncate or refuse oversized intermediate/cell strings on cell commit, spill, or wire serialization, and whether chained formulas can feed oversized `ExcelText` into `FILTERXML`/`REGEX*` without hitting a cap.
6. **`FloatStatus` (`!Sync` `Cell<bool>`) isolation and `FunctionCallScratch` lifecycle:** `calc-func` assumes `calc-fml`/`calc-engine` allocates a fresh `FloatStatus` per formula evaluation (and per `D*` criterion) without sharing across worker threads, and calls `FunctionCallScratch::abandon()` if a resumable `invoke_slice` task is dropped or cancelled mid-flight (especially since `call.rs:1067-1072` does not run `float_status::end` if `start(...)` returns `Err(fault)`).
7. **`IdAllocator` workbook-scoping and `from_parts` trust boundary:** `calc-value/src/id.rs` documents that `IdAllocator` IDs are unique only within one allocator and `from_parts(slot, generation)` constructs unvalidated IDs for cross-worker wire messages. Pass 3 must verify that `calc-engine`, `calc-host`, and web/desktop worker boundaries never mix IDs across workbooks or index internal tables directly with unvalidated `from_parts` slots.
