# Pass 2 Deep Correctness & Systems Audit — Slice P2-02 (`calc-doc`, `calc-xml`, `calc-doc-model`, `calc-verdict`)

**Scope Audited:**
- `DnaCalc/crates/calc-doc/src/{zip/mod.rs, zip/name.rs, opc.rs, policy.rs, encryption.rs, password.rs, vba.rs, lib.rs, xls/*, xlsb/*, save/{array_metadata.rs, sheet.rs, structural.rs, template_merge.rs, protection.rs, book_settings.rs, text.rs, reader.rs, mod.rs}, load/sheet.rs}`
- `DnaCalc/crates/calc-xml/src/{xml.rs, tree.rs, ribbon.rs}`
- `DnaCalc/crates/calc-doc-model/src/{root.rs, cells.rs, wire/{mod.rs, json.rs, value.rs, capability.rs}}`
- `DnaCalc/tools/calc-verdict/src/{json.rs, typed.rs, verdict.rs, witness.rs}`

**Summary Counts by Severity:**
- **CRITICAL:** 0
- **HIGH:** 7
- **MEDIUM:** 4
- **LOW:** 2

---

## Findings

### 1. [HIGH] Unchecked `u64` Addition on Untrusted ZIP64 EOCD Size Causes Debug Panic and Release Length-Check Bypass (`DnaCalc/crates/calc-doc/src/zip/mod.rs:252`)

- **Failure Mechanism:**
  When `zip::read_archive` detects a ZIP64 locator before the EOCD record (`zip/mod.rs:161-164`), it calls `read_zip64_end` (`zip/mod.rs:236-265`). After reading the 56-byte ZIP64 EOCD record at `offset`, line 252 checks:
  ```rust
  if le32(&record, 0) != ZIP64_END_SIGNATURE || offset.checked_add(12 + le64(&record, 4)) != Some(locator_offset) {
      return Err(OpenError::Zip64Archive);
  }
  ```
  `le64(&record, 4)` is an untrusted 64-bit integer (`size_of_zip64_eocd_record`) read directly from the input archive.
  1. **Debug / overflow-checks builds:** Any crafted ZIP64 EOCD record with bytes `4..12` set to `0xFFFF_FFFF_FFFF_FFF4..=0xFFFF_FFFF_FFFF_FFFF` (`>= u64::MAX - 11`) triggers an immediate integer overflow **panic** (`attempt to add with overflow`) inside `calc_doc::open()`.
  2. **Release builds:** `12 + le64(&record, 4)` wraps modulo $2^{64}$. An attacker can set `size_of_zip64_eocd_record = u64::MAX - 11 + (locator_offset - offset)` (an ~18 EiB invalid size) so that `12 + le64(&record, 4)` wraps to `locator_offset - offset`, bypassing the ZIP64 EOCD length validation.
- **Code Reference:** `DnaCalc/crates/calc-doc/src/zip/mod.rs:236-265` (`read_zip64_end`, specifically line 252; `le64` at lines 111-113).
- **Minimal Fix:**
  ```rust
  let record_size = le64(&record, 4).checked_add(12);
  if le32(&record, 0) != ZIP64_END_SIGNATURE
      || record_size.and_then(|size| offset.checked_add(size)) != Some(locator_offset)
  {
      return Err(OpenError::Zip64Archive);
  }
  ```

---

### 2. [HIGH] Unbounded `spinCount` (`u32::MAX` = 4.29B SHA-512 Rounds) in `PasswordHash::matches` and 10M-Round Unoptimized SHA-1 CPU DoS in Agile Encryption (`DnaCalc/crates/calc-doc/src/password.rs:26,75,126`, `DnaCalc/crates/calc-doc/src/encryption.rs:25,90,98-108,330`)

- **Failure Mechanism:**
  1. **Unbounded `spinCount` in worksheet/workbook protection (`password.rs`):** `PasswordHash::of` (`password.rs:26`) parses `spinCount` from untrusted `<sheetProtection>`, `<workbookProtection>`, or `<protectedRange>` XML attributes as an arbitrary `u32` with **no upper bound**. When a host calls `PasswordHash::matches(password)` (`password.rs:64-76`), line 75 passes `self.spin_count` directly to `sha512(&salt, password, self.spin_count, false)` (`password.rs:109-137`), which runs `for round in 0..spin_count` (`password.rs:126`). A trivial `.xlsx` containing `<sheetProtection algorithmName="SHA-512" hashValue="AAAA" saltValue="AAAA" spinCount="4294967295"/>` forces **4,294,967,295 SHA-512 compressions**, hanging the calling thread (especially single-threaded `wasm32` UI/worker threads) for minutes to hours.
  2. **10M-round SHA-1 allocation storm in Agile `EncryptionInfo` (`encryption.rs`):** `MAX_SPIN = 10_000_000` (`encryption.rs:25,330`) allows 10 million hash iterations on untrusted files. Worse, when `hashAlgorithm="SHA1"`, `Hash::spun` (`encryption.rs:98-108`) invokes `Hash::of` (`encryption.rs:90`):
     ```rust
     Self::Sha1 => crate::xls::sha1(&pieces.concat()).to_vec(),
     ```
     Each of the 10,000,000 loop iterations executes `pieces.concat()` (heap allocation), `crate::xls::sha1` (`data.to_vec()` heap allocation + unoptimized pure-Rust SHA-1), and `.to_vec()` (third heap allocation) — **30 million heap allocations** and 10M unoptimized SHA-1 rounds per `open_with_password()` call.
- **Code Reference:**
  - `DnaCalc/crates/calc-doc/src/password.rs:20-29` (`PasswordHash::of`), `:64-76` (`PasswordHash::matches`), `:109-137` (`sha512`).
  - `DnaCalc/crates/calc-doc/src/encryption.rs:25` (`MAX_SPIN`), `:83-108` (`Hash::of`, `Hash::spun`), `:329-332` (`agile`).
- **Minimal Fix:**
  - Cap `spin_count` in `PasswordHash::matches` (e.g., refuse with `Err("a password spin count past the limit")` above a policy-bounded cap such as `1_000_000`, consistent with Excel's standard 100,000).
  - Lower or make `MAX_SPIN` configurable via `PackageLimits` (default e.g. `1_000_000`), and in `Hash::spun` reuse fixed stack buffers (like `password::sha512` already does) instead of allocating via `pieces.concat()` + `.to_vec()` per round.

---

### 3. [HIGH] Unescaped XML Interpolation in `PasswordHash::attributes()` Enables XML Injection / Corrupt Worksheet Output on Save (`DnaCalc/crates/calc-doc/src/password.rs:32-44`, `DnaCalc/crates/calc-doc/src/save/protection.rs:23,57`)

- **Failure Mechanism:**
  `PasswordHash` exposes `pub` string fields (`algorithm`, `hash`, `salt`, `legacy`), and `PasswordHash::of(element)` (`password.rs:20-29`) populates them directly with **XML-unescaped** attribute text from untrusted `.xlsx` `<sheetProtection>` and `<protectedRange>` elements.
  On save, `save/protection.rs:23` (writing `<sheetProtection>`) and `save/protection.rs:57` (writing `<protectedRange>`) splice `PasswordHash::attributes()` (`password.rs:32-44`) verbatim into XML:
  ```rust
  if !self.legacy.is_empty() {
      out += &format!(" password=\"{}\"", self.legacy);
  }
  if !self.hash.is_empty() {
      out += &format!(
          " algorithmName=\"{}\" hashValue=\"{}\" saltValue=\"{}\" spinCount=\"{}\"",
          self.algorithm, self.hash, self.salt, self.spin_count
      );
  }
  ```
  None of `self.legacy`, `self.algorithm`, `self.hash`, or `self.salt` is XML-attribute-escaped. If an opened workbook carries e.g. `<sheetProtection password="0000&quot; sheet=&quot;0" .../>` or `<protectedRange algorithmName="SHA-512&quot;>&lt;injected/&gt;" hashValue="x" .../>` (decoded by `calc-xml` into raw `"`/`<`/`>`), or a caller supplies such text, saving produces **XML attribute/element injection or malformed XML** that fails to re-open. (By contrast, `rewrite_workbook` at `save/protection.rs:105-128` routes the same fields through `RawTag::rebuilt` / `attribute_value`.)
- **Code Reference:** `DnaCalc/crates/calc-doc/src/password.rs:20-44` (`PasswordHash::of`, `PasswordHash::attributes`), `DnaCalc/crates/calc-doc/src/save/protection.rs:20-41` (`element`), `:49-62` (`rewrite_ranges`).
- **Minimal Fix:** Escape every attribute value in `PasswordHash::attributes()` using `crate::save::text::attribute_value` (and reject/escape XML-illegal control characters `< 0x20` other than `\t\n\r`).

---

### 4. [HIGH] Raw String-Search XML Splicing in `save/array_metadata.rs` Panics and Emits Malformed XML / Illegal ZIP Paths (`DnaCalc/crates/calc-doc/src/save/array_metadata.rs:72-86,108-120,158-167,209,493-509,527,695-700,720-721`)

- **Failure Mechanism:**
  `save/array_metadata.rs` edits existing `xl/metadata.xml`, `rdrichvalue.xml`, `rdrichvaluestructure.xml`, and `rdRichValueWebImage.xml` via raw `str::find` / `str::rfind` byte slicing with `.expect(...)` instead of the spanned `XmlReader` + `RawTag` + `Splice` machinery used elsewhere in `calc-doc`:
  1. **Slice-order panic (`array_metadata.rs:493-509`):** `structure_index` searches the entire `structures_text` via `structures_text.find(wanted)`. If an XML comment preceding `<rvStructures>` contains the literal structure tag `<s t="_error"><k n="errorType" t="i"/></s>`, `at < s_root`, so `from = s_root + "<rvStructures".len() > at` and `&structures_text[from..at]` **panics** (`slice index starts at ... but ends at ...`).
  2. **Panics on valid XML 1.0 & unvalidated parts (`array_metadata.rs:73,78,116,119,141,159,165,209,354,527`):** `read_text()` (`:797-803`) only validates UTF-8, not XML structure, so any malformed `rdrichvalue.xml`/`rdrichvaluestructure.xml`/`metadata.xml` (when `dynamic == false`) triggers `.expect("a start tag ends")` / `.expect("the element closes")`. Even on **100% valid XML 1.0** accepted by `calc-xml`:
     - A closing tag with legal trailing whitespace (`</metadataTypes >`) panics `append()` at `:165` (`.expect("the element closes")`).
     - An XML comment `<!-- <metadataTypes> -->` matched by `start_tag()` panics `append()` at `:165` if no `</metadataTypes>` follows.
     - A single-quoted attribute `count='1'` or tab before `count` (`<metadataTypes\tcount="1">`) misses `tag.find(" count=\"")` (`:75`), so `set_count` appends a **duplicate `count="..."` attribute** (malformed XML).
     - An attribute value containing a legal literal `>` (`foo="a>b"`) causes `text[at..].find('>')` (`:73,116,119,159`) to stop *inside the attribute value*, splicing `count="..."` or child elements into the middle of the attribute.
  3. **Self-closing root `<metadata/>` corruption (`array_metadata.rs:209,527`):** If an opened package has a valid empty `<metadata xmlns="..."/>`, `let insert = root + text[root..].find('>').expect(...) + 1` points *past* `/>` and inserts `<metadataTypes ...>` after the closed root element, emitting invalid multi-root XML.
  4. **Illegal absolute ZIP entry name (`array_metadata.rs:720-721`):**
     ```rust
     let (folder, file) = name.rsplit_once('/').unwrap_or(("", &name));
     let rels_name = format!("{folder}/_rels/{file}.rels");
     ```
     If an existing `rdRichValueWebImage` part sits at the package root (no `/`), `rels_name` becomes `"/_rels/<file>.rels"` (leading `/`). `save/mod.rs:1845` writes this entry verbatim into the ZIP, and re-opening it fails with `OpenError::UnsafeEntryName { reason: UnsafeName::Absolute }` (`zip/name.rs:11`).
  5. **Unescaped XML-illegal control characters (`array_metadata.rs:695-700`):** `xml_escaped` only escapes `&`, `<`, `>`, `"`, omitting control characters (`< 0x20` other than `\t\n\r`, plus `\u{FFFE}`/`\u{FFFF}`) in `image.alt_text` (`:690`) and `image.source` (`:760`), which produces unopenable XML when a formula passes control characters to `IMAGE()`.
- **Code Reference:** `DnaCalc/crates/calc-doc/src/save/array_metadata.rs:72-86,108-120,139-167,206-252,340-361,493-542,695-700,720-721,797-803`.
- **Minimal Fix:** Parse and splice `metadata.xml`, `rdrichvalue.xml`, `rdrichvaluestructure.xml`, and `rdRichValueWebImage.xml` using `save::reader::Reader` + `RawTag` + `Splice` (handling empty/self-closing elements, single/double quotes, comments, and whitespace in closing tags uniformly, returning `SaveRefusal::InvalidPart` on error); fix `rels_name` to `if folder.is_empty() { format!("_rels/{file}.rels") } else { format!("{folder}/_rels/{file}.rels") }`; and use `save::text::xstring` / `attribute_value` for image text/URLs.

---

### 5. [HIGH] Unchecked `u32` Arithmetic Overflow in Structural Save on Untrusted DrawingML & VML Anchor Coordinates (`DnaCalc/crates/calc-doc/src/save/structural.rs:1782,1828,1833,1835,2257,2267,2293,2303-2308`)

- **Failure Mechanism:**
  During structural saves (after inserting or deleting rows/columns), `save/structural.rs` parses 0-based anchor coordinates directly from untrusted DrawingML and VML parts as arbitrary `u32` values with **no upper-bound validation** against `MAX_ROWS`/`MAX_COLUMNS`, then performs unchecked `+ 1` and `+` additions:
  1. **DrawingML & control anchors (`structural.rs:1782,1828,1833,1835`):** `control_anchors()` (and `drawing()`) parses `<xdr:row>` / `<xdr:col>` with `.parse::<u32>()`. `Pass::anchor()` then computes:
     ```rust
     let new_from = clamped(self.edit, from + 1) - 1;
     ...
     new_from + corner.position.saturating_sub(from)
     ...
     clamped(self.edit, corner.position + 1) - 1
     ```
     If an untrusted workbook has `<xdr:row>4294967295</xdr:row>` (`u32::MAX`), `from + 1` or `corner.position + 1` **panics on integer overflow in debug**, and wraps to `0` in release (where `clamped(edit, 0)` returns `0` and `0 - 1` underflows to `u32::MAX`). Similarly, for `oneCell` with `from = 0, corner.position = u32::MAX`, an insertion shifts `new_from >= 1`, so `new_from + u32::MAX` overflows `u32`.
  2. **VML note & control anchors (`structural.rs:2257,2267,2293,2303-2308`):** `vml()` parses `<x:Row>`/`<x:Column>` as `u32` and computes `moved_cell(edit, (row + 1, column + 1))`. `vml_anchor_moved()` parses 8 comma-separated `u32`s from `<x:Anchor>` and computes `clamped(edit, values[first] + 1) - 1`, `clamped(edit, values[last] + 1) - 1`, and `moved[first] + values[last].saturating_sub(values[first])`. Any `4294967295` coordinate panics in debug and wraps/underflows in release.
- **Code Reference:** `DnaCalc/crates/calc-doc/src/save/structural.rs:1775-1841` (`control_anchors`, `anchor`), `:2253-2317` (`vml`, `vml_anchor_moved`).
- **Minimal Fix:** Use `checked_add(1)` (rejecting coordinates `>= edit.axis().size()` or clamping with `saturating_add(1)` before `clamped`, and `saturating_sub(1)` / `saturating_add` for `oneCell` span preservation capped at `edit.axis().size() - 1`).

---

### 6. [HIGH] `XmlTree::insert` Lacks Cycle and Depth Checks (Infinite Loop / Stack Overflow) and Emits Malformed XML on Re-Binding / Comments / PIs (`DnaCalc/crates/calc-xml/src/tree.rs:231-233,241-253,256-264,292-325,339-361,370-403`)

- **Failure Mechanism:**
  `calc_xml::XmlTree` backs VBA/COM `CustomXMLPart` DOM manipulation (`tree.rs:1-2`), exposing `add`, `fragment`, `take_out`, `insert`, `set_text`, `is_in`, `text`, and `xml` as `pub` APIs:
  1. **Ancestor-cycle infinite loop / stack overflow (`tree.rs:292-325`):** `insert(parent, id, before)` checks only `node.parent.is_some()` and `into.kind`; it **never checks whether `parent == id` or `parent` is a descendant of `id`**. Detaching a subtree root `a` (`take_out(a)` or `fragment("<a><b/></a>")`) and calling `tree.insert(b, a, None)` (or `tree.insert(a, a, None)`) succeeds and creates a parent cycle `a -> b -> a`. Immediately on line 323 (`self.bind(id)`), `namespace_of` (`tree.rs:245-251`) loops forever (`while let Some(node) = next.map(...) { next = node.parent; }`) if the prefix is undeclared; if `bind` exits early, any call to `is_in()` (`:231-233`), `text()` (`:256-264`), or `xml()`/`write()` (`:370-403`) **recursively overflows the stack and aborts the process**.
  2. **Unbounded tree depth on mutation (`tree.rs:292-325`):** While `XmlTree::parse` enforces `XmlLimits::default().max_depth = 256` via `XmlReader`, `insert()` enforces no depth cap. Repeatedly nesting nodes via macro DOM calls builds arbitrarily deep trees that stack-overflow `is_in()`, `text()`, and `write()`.
  3. **Duplicate `xmlns` emission in `bind()` (`tree.rs:339-361`):** Lines 341 and 360 unconditionally call `.declared.push((prefix, namespace))` without replacing an existing entry for the same prefix. If an element already declared `xmlns="urn:old"` (e.g., from `fragment` or prior binding) and is bound to `""` or `"urn:new"`, `write()` (`:382-384`) emits **two `xmlns="..."` attributes** on the same element (malformed XML).
  4. **Unsanitized `Comment` and `ProcessingInstruction` serialization (`tree.rs:400-401`):** `write()` formats `<!--{}-->` and `<?{} {}?>` directly from `node.value` without rejecting or sanitizing `--` / trailing `-` (comments) or `?>` (PIs), allowing DOM edits via `XmlNode::new` / `set_text` to emit malformed XML.
- **Code Reference:** `DnaCalc/crates/calc-xml/src/tree.rs:231-264`, `:292-361`, `:370-403`.
- **Minimal Fix:**
  - In `insert()`: walk `parent` up via `.parent` to reject cycles (`cur == id`) and enforce a maximum depth (e.g. `256`), and check `id`/`parent` bounds rather than panicking on out-of-range indices.
  - In `bind()`: update an existing `(prefix, uri)` entry in `declared` in place instead of pushing a duplicate.
  - Reject `--`/trailing `-` in comment values and `?>` in PI values (or validate in `set_text`/`insert`).

---

### 7. [HIGH] Irregular-Archive Full-Package Eager Decompression & Double Rebuild at `open()` Time Enables 4 GiB Memory DoS from ~100 KB ZIPs (`DnaCalc/crates/calc-doc/src/opc.rs:225-246,288-314`, `DnaCalc/crates/calc-doc/src/policy.rs:36-45`)

- **Failure Mechanism:**
  `opc.rs:3-5` states that opening reads only `[Content_Types].xml` and `.rels` parts, decompressing all other parts lazily. However, `Package::open` (`opc.rs:285-314`) checks `if archive.irregular || misnamed` — triggered by **any** trivial irregularity on an untrusted file (a single `\` in one entry name, a `FLAG_LEVEL` mismatch between one local header and its central record, a ZIP64 record, or `[content_types].xml` casing).
  When triggered, `opc.rs:299` calls `rebuilt(source, &archive, &[], |_| None)?` (`opc.rs:225-246`), which decompresses **every entry in the entire archive** via `zip::read_content` and re-compresses them into a new `Vec<u8>` via `save::new_archive_from`, and if any `<Override PartName>` in `[Content_Types].xml` differs in ASCII case from its ZIP entry name, `opc.rs:313` runs `rebuilt()` a **second time** while holding the first rebuilt archive in memory.
  Because `PackageLimits::default()` (`policy.rs:36-45`) sets `expansion_ratio_floor = 64 MiB` and `max_expanded_bytes = 4 GiB`, an attacker can craft a ~100 KB ZIP containing 64 entries of 64 MiB zeros (each `<= 64 MiB`, so `max_expansion_ratio = 200` is never enforced) plus a single backslash `\` or lowercase `[content_types].xml`. Calling `calc_doc::open()` alone forces decompression and re-deflation of **4 GiB** (up to **8 GiB** across two rebuilds), exhausting CPU and causing OOM (especially on 32-bit `wasm32`).
- **Code Reference:** `DnaCalc/crates/calc-doc/src/opc.rs:225-246` (`rebuilt`), `:280-314` (`Package::open`), `DnaCalc/crates/calc-doc/src/policy.rs:34-47` (`PackageLimits::default`), `DnaCalc/crates/calc-doc/src/zip/mod.rs:369-379`.
- **Minimal Fix:**
  - Enforce a strict total-decompressed budget (and/or aggregate package expansion ratio check across all entries, not only per-entry above 64 MiB) before `rebuilt()`, or defer archive normalization to `prepare_save` instead of eagerly decompressing every part during `open()`.
  - Combine the two `rebuilt()` passes in `opc.rs:299-313` into one pass by reading `[Content_Types].xml` before rebuilding so irregular archives are never rebuilt twice.

---

### 8. [MEDIUM] Unchecked `count as usize * 2` Multiplication Overflow on 32-bit (`wasm32`) in XLSB Table Column Preservation (`DnaCalc/crates/calc-doc/src/xlsb/back/table.rs:238-240`)

- **Failure Mechanism:**
  When saving edits back to `.xlsb`, `xlsb/back/table.rs:235-241` preserves an opaque query-field header from the original `BrtBeginListCol` binary record:
  ```rust
  let count = u32::from_le_bytes(body.get(24..28).ok_or("a short record")?.try_into().expect("four bytes"));
  let size = if count == u32::MAX { 0 } else { count as usize * 2 };
  (u32::from_le_bytes(field.try_into().expect("four bytes")), body.get(24..28 + size).ok_or("a short record")?)
  ```
  On 32-bit targets (`wasm32-unknown-unknown`, which `calc-doc` explicitly targets as `"portable"`):
  - Any untrusted `.xlsb` with `count` in `0x8000_0000..0xFFFF_FFFF` overflows `count as usize * 2` (**panic** in debug; wraps silently in release — e.g., `count = 0x8000_0000` wraps `size` to `0`, so `body.get(24..28)` succeeds and copies a corrupted 4-byte length prefix claiming $2^{31}$ UTF-16 units with 0 bytes of payload into the saved `.xlsb`!).
  - Similarly, `count` in `0x7FFF_FFF2..=0x7FFF_FFFF` overflows `28 + size`.
- **Code Reference:** `DnaCalc/crates/calc-doc/src/xlsb/back/table.rs:235-244`.
- **Minimal Fix:**
  ```rust
  let end = if count == u32::MAX {
      28usize
  } else {
      usize::try_from(count)
          .ok()
          .and_then(|n| n.checked_mul(2))
          .and_then(|size| 28usize.checked_add(size))
          .ok_or("a short record")?
  };
  (u32::from_le_bytes(field.try_into().expect("four bytes")), body.get(24..end).ok_or("a short record")?)
  ```

---

### 9. [MEDIUM] Unbounded Recursion via Nested `"array:..."` Strings and Lenient Decode in `calc-verdict/src/witness.rs` (`DnaCalc/tools/calc-verdict/src/witness.rs:180-188,214-243,616-622,636`)

- **Failure Mechanism:**
  1. **Stack overflow bypassing `serde_json` recursion limit (`witness.rs:180-188,214-243`):** `scalar()` checks if a `Value::String` starts with `"array:"`, parses its remainder via a fresh `serde_json::from_str::<Value>(body)` (which resets `serde_json`'s 128-level recursion limit to 0), and recursively invokes `decode_argument(&rows, path)`. Because `decode_argument` evaluates `scalar()` on every inner cell *before* `CalcArray::from_rows` checks nesting, a crafted JSON string `"array:[\"array:[...]\"]"` nested $N$ times recurses `decode_argument -> scalar -> serde_json::from_str -> decode_argument` $N$ times on the native call stack until stack overflow.
  2. **Silent truncation & error swallowing in `result_index` (`witness.rs:616-622,689`):** `result_index()` casts `r.as_u64()? as usize` (silently truncating `> u32::MAX` on 32-bit `wasm32`) and returns `Option`, so malformed witness files with `"result_index": "bad"` or `"result_index": [-1, 1]` silently drop `result_index` to `None` instead of failing `WitnessSet::decode`.
  3. **Duplicate keys & unknown fields accepted in `WitnessSet::decode` (`witness.rs:636`):** Unlike `CaptureRecord`/`ResultSet`/`EvaluationRecord` (which use `crate::json::parse` to reject duplicate keys and unknown fields), `WitnessSet::decode` uses `serde_json::from_slice::<Value>` directly, silently overwriting duplicate keys (last-wins) and ignoring unknown fields.
- **Code Reference:** `DnaCalc/tools/calc-verdict/src/witness.rs:180-243` (`scalar`, `decode_argument`), `:616-622` (`result_index`), `:627-703` (`WitnessSet::decode`).
- **Minimal Fix:**
  - Pass a `allow_array: bool` (or depth cap `<= 1`) into `scalar()` so `"array:..."` prefix decoding is only permitted at top-level argument decoding (never inside array elements).
  - Return `Result<Option<(usize, usize)>, String>` from `result_index` using `usize::try_from` and rejecting malformed shapes.

---

### 10. [MEDIUM] Eager Record-Stream & Formula-Stack Memory Amplification (12–64×) in XLSB and BIFF Parsers (`DnaCalc/crates/calc-doc/src/xlsb/records.rs:24-63`, `DnaCalc/crates/calc-doc/src/xls/records.rs:41-69`, `DnaCalc/crates/calc-doc/src/xlsb/formula.rs:444-467,735-740`)

- **Failure Mechanism:**
  1. **XLSB record vector amplification (`xlsb/records.rs:24-63`):** `records()` materializes every record of a binary part into `Vec<Record<'_>>` upfront. Each 2-byte empty record (`0x00, 0x00`) produces a 24-byte `Record<'_>` on 64-bit (**12× amplification**, up to ~24× during `Vec` reallocation). A ~64 KB deflated entry expanding to 64 MiB (at `expansion_ratio_floor`, bypassing `max_expansion_ratio`) allocates **768 MiB – 1.5 GiB** in `records()`.
  2. **BIFF record vector amplification (`xls/records.rs:41-69`):** `read_all()` allocates a 56-byte `Record<'_>` (including an empty `Vec<&[u8]>`) per 4-byte empty BIFF record (**14× amplification**, up to ~28× with `Vec` doubling).
  3. **Formula stack total-size bypass (`xlsb/formula.rs:444-467,735-740`):** `MAX_FORMULA_TEXT_BYTES` (`262_144`) bounds `pending` (`:451`) and `stack.last()` (`:737`) individually, but **not total bytes across `stack`**. Repeating `1024 × PtgAttrSpace(0x00, 255)` (4,096 bytes) followed by `1 × PtgMissArg` (1 byte) pushes a 261 KB string onto `stack` and resets `pending` to 0 — achieving **~64× memory amplification** inside a single XLSB formula record before failing at line 743.
- **Code Reference:** `DnaCalc/crates/calc-doc/src/xlsb/records.rs:24-63`, `DnaCalc/crates/calc-doc/src/xls/records.rs:41-69`, `DnaCalc/crates/calc-doc/src/xlsb/formula.rs:123,444-467,735-740`.
- **Minimal Fix:**
  - Track cumulative `stack_bytes` in `xlsb/formula.rs::print_marked` and reject when `stack_bytes > MAX_FORMULA_TEXT_BYTES` (and cap `stack.len()`).
  - Cap record count in `xlsb::records::records` and `xls::records::read_all` (or stream records via an iterator instead of upfront `Vec` materialization).

---

### 11. [MEDIUM] Plaintext Password/Key Retention Without Zeroization and `OpenPolicy::xml` Bypass in `encryption.rs` (`DnaCalc/crates/calc-doc/src/encryption.rs:34-39,191,316`)

- **Failure Mechanism:**
  1. **No zeroization of secret material (`encryption.rs:34-39,98-108,231-275,348-373,386-450`):** `Encryption { password: String, secret: Vec<u8> }` derives `Clone`, is retained on `Package` for the entire lifetime of an opened encrypted workbook, and implements no zeroizing `Drop`. Likewise, temporary UTF-16LE password buffers (`encryption.rs:102`) and derived AES keys (`:258,351,365,395`) are dropped without zeroization, leaving plaintext passwords and package encryption keys in freed heap memory.
  2. **Caller `OpenPolicy::xml` ignored on `EncryptionInfo` (`encryption.rs:191,316`):** `agile()` parses the untrusted `EncryptionInfo` XML stream with `XmlPart::from_bytes(INFO, xml.to_vec())`, hardcoding `XmlLimits::default()` rather than the caller's `policy.xml`. In addition, `decrypt()` (`encryption.rs:191`) materializes the full `EncryptionInfo` and `EncryptedPackage` CFB streams via `compound.read(...)` before checking `limits.max_package_bytes` (`payload()` at `:219`).
- **Code Reference:** `DnaCalc/crates/calc-doc/src/encryption.rs:34-46,174-200,316`.
- **Minimal Fix:**
  - Implement a `Drop` for `Encryption` (and a small `Zeroizing` wrapper for key/password byte buffers) using `core::ptr::write_volatile` + `compiler_fence(Ordering::SeqCst)` (or the `zeroize` crate).
  - Pass `policy: &OpenPolicy` into `encryption::decrypt` so `agile()` constructs `XmlPart::new(INFO.into(), xml.to_vec(), policy.xml)`, and check CFB stream length against `limits.max_package_bytes` before reading `EncryptedPackage`.

---

### 12. [LOW] `u64` to `usize` Truncation Before `.min(CHUNK)` in `zip::each_chunk` Risks Infinite Loop on 32-bit Targets (`DnaCalc/crates/calc-doc/src/zip/mod.rs:561,564`)

- **Failure Mechanism:**
  In `zip::each_chunk`:
  ```rust
  let mut buffer = vec![0; ((end - start) as usize).min(CHUNK)];
  let mut offset = start;
  while offset < end {
      let len = ((end - offset) as usize).min(CHUNK);
      source.read_at(offset, &mut buffer[..len])?;
      visit(&buffer[..len])?;
      offset += len as u64;
  }
  ```
  Casting `(end - start)` and `(end - offset)` to `usize` *before* clamping with `.min(CHUNK)` truncates `u64` to 32 bits on `wasm32`. Under default `PackageLimits` (`max_package_bytes = 1 GiB`), `end - start <= 1 GiB` so truncation does not trigger; however, if a caller configures `max_package_bytes >= 4 GiB` on 32-bit and `end - offset` is a nonzero multiple of $2^{32}$, `len` truncates to `0`, causing an **infinite loop** (or a slice-bounds panic in `&mut buffer[..len]` if `end - start` truncated to `< CHUNK` while a later iteration has `len > buffer.len()`).
- **Code Reference:** `DnaCalc/crates/calc-doc/src/zip/mod.rs:555-570` (`each_chunk`).
- **Minimal Fix:**
  ```rust
  let mut buffer = vec![0; (end - start).min(CHUNK as u64) as usize];
  ...
  let len = (end - offset).min(CHUNK as u64) as usize;
  ```

---

### 13. [LOW] Unchecked `serde_json/arbitrary_precision` Feature-Unification Hazard in `calc-doc-model` and `calc-verdict` (`DnaCalc/crates/calc-doc-model/src/wire/json.rs:13-20,76-82`, `DnaCalc/tools/calc-verdict/src/json.rs:14-16,91-97`)

- **Failure Mechanism:**
  Both `calc-doc-model::wire::json::NodeVisitor` and `calc-verdict::json::NodeVisitor` document that they rely on `serde_json` being compiled **without** its `arbitrary_precision` feature anywhere in the Cargo dependency graph. Workspace verification confirms `arbitrary_precision` is currently **not enabled** in `DnaCalc`'s `Cargo.toml` or `Cargo.lock`. However, because Cargo features unify globally across any downstream workspace or binary, if any consumer or transitive dependency enables `serde_json/arbitrary_precision`, `serde_json` routes floating-point and >`u64` numbers to `Visitor::visit_map` as `{"$serde_json::private::Number": "<raw>"}`. Both `NodeVisitor::visit_map` implementations silently build `Node::Object` instead of `Node::OtherNumber`, changing refusal diagnostics and violating wire/verdict decode contracts without any compile-time or runtime detection.
- **Code Reference:** `DnaCalc/crates/calc-doc-model/src/wire/json.rs:13-20,76-82`, `DnaCalc/tools/calc-verdict/src/json.rs:14-16,91-97`.
- **Minimal Fix:** In both `NodeVisitor::visit_map` implementations, check whether the map has a single entry whose key is `"$serde_json::private::Number"` with a `Node::Text(_)` value and map it to `Node::OtherNumber` (making both parsers resilient even if `arbitrary_precision` is unified externally).

---

## Verified Clean / Non-Findings (Checked & Confirmed Sound)

- **`calc-doc-model` (`root.rs`, `cells.rs`, `wire/value.rs`):**
  - `ModelRoot::apply` (`root.rs:871-1463`) operates purely on `&self` with copy-on-write local working state (`touched`, `layout`, `names`); early `?` returns leave `self` completely unmutated.
  - `Arc::try_unwrap(root).expect(...)` (`root.rs:613`) unwraps a locally constructed `Arc` with provably refcount 1.
  - `CellPage` / `SheetPages` (`cells.rs`) invariants are guarded by compile-time `const` assertions (`cells.rs:31-35`) and validated `CellKey`/`GridArea` inputs.
  - `wire/value.rs:133-143` encodes floats as exact 16-hex-digit IEEE-754 bit patterns and refuses non-finite `NaN`/`Inf` via `FiniteNumber::from_bits`.
- **`calc-verdict` (`verdict.rs`, `typed.rs`):**
  - Honesty and denominator invariants hold strictly: `NotModeled`, `Failed`, `Missing`, `Stale`, `FileCached`, and `Unproven` are never counted as `calculated` or `matched`; `denominator` equals `capture.formulas.len()`; `not_calculated_equal_to_expectation` tracks false passes apart; `AgreedRejection` is separated from `matched` and `calculated`.
  - `typed.rs` encodes/compares all floats (including `-0.0`, `Inf`, `NaN` payloads) by exact 64-bit representation (`to_bits()`) and maps non-finite mismatches to `Severity::Gross`.
- **`calc-xml` (`xml.rs`, `ribbon.rs`):**
  - `XmlReader` (`xml.rs`) enforces `max_depth`, `max_attributes`, UTF-8, `<!DOCTYPE` refusal, undefined-entity refusal, and unbound-prefix refusal uniformly in both `next_event()` and `skip_element()` with zero panics/unwraps.
  - `RibbonDocument::parse` (`ribbon.rs`) bounds recursion via `XmlReader`'s `max_depth` (`256`) and validates trailing events after `</customUI>`.
- **`calc-doc/src/vba.rs` & `zip/name.rs`:**
  - `vba::read` checks `VbaReadPolicy::max_project_bytes` (default 8 MiB) both before (`entry.size()`) and after (`bytes.len()`) decompression and treats `vbaProject.bin` as opaque bytes.
  - `zip/name.rs::check` blocks empty names, leading `/`, colons, ASCII control characters, empty path segments, and `.` / `..` segments (after normalizing `\` to `/`).
- **`calc-doc/src/save/template_merge.rs`:**
  - Verified `r.resolved.as_ref().unwrap()` at lines 508, 509, 517, and 609 are all pre-validated by earlier `ok_or_else` checks at lines 379, 396-399, and 492-498.

---

## Cross-Crate Assumptions (For Pass 3 Verification)

1. **`calc-doc` -> `calcvba-ovba::cfb` (`xls/cfb.rs`, `encryption.rs:179,186`, `xls/mod.rs:130,148`):**
   - `calc-doc` passes untrusted `.xls` and encrypted `.xlsx`/`.xlsb` compound files directly to `calcvba_ovba::cfb::Compound::open(bytes)` and `compound.read(name)` with **no independent stream-size cap or FAT-cycle check** prior to `compound.read()`. `calc-doc` assumes `calcvba-ovba::cfb` is panic-free on hostile CFB headers/FAT/MiniFAT/DIFAT, rejects FAT sector loops, and bounds returned stream sizes strictly by input buffer length (never amplifying `bytes.len()`).
   - `encryption.rs:445` assumes `calcvba_ovba::cfb_write::write` produces a spec-valid compound file without panicking on large `EncryptedPackage` streams.
2. **`calc-doc` -> `calc-fml` (`load/sheet.rs:1013`, `save/template_merge.rs:35`, `save/structural.rs:305,316`):**
   - `load/sheet.rs` and `save/template_merge.rs` assume `calc_fml::parse_formula` and `calc_fml::reference::template_key` never panic or stack-overflow on untrusted formula strings up to `FORMULA_MAX_UTF16_CODE_UNITS` (including unpaired surrogates / deeply nested expressions).
   - `save/structural.rs` assumes caller-supplied `FormulaRewriter` (`calc-engine`'s `ReferenceRewriter`) returns valid Excel formula text without XML-illegal control characters or unescaped syntax, and never panics when invoked on untrusted VML/chart/extension formula text.
3. **`calc-doc` -> `calc-doc-model` (`load/sheet.rs:1526-1529`, `save/sheet.rs:233,244,1043,1103,1125`):**
   - `save/sheet.rs` assumes every formula in `changes` has a precomputed entry in `self.job.forms` (`:1103` `.expect(...)`) and every dynamic array in `changes` has `self.job.dynamic_cm == Some(...)` (`:1125` `.expect(...)`), relying on `save/author.rs` and `ModelRoot` invariants to stay synchronized across all edit/structural paths.
   - `save/sheet.rs:1052` assumes every `text_sources` byte vector stored in `ModelRoot::definitions()` is a valid `<c>` XML element with no leading non-`<c` bytes (safe only if no caller injects arbitrary bytes via `WorkbookOp::SetTextSources`, which `ModelRoot::apply` at `root.rs:992-997` does **not** XML-validate!).
   - **Pass 3 flag:** Verify whether `WorkbookOp::SetTextSources` can be reached from untrusted/host callers with non-`<c>` bytes, which would panic `save/sheet.rs:1052` (`.expect("validated retained text cell")`)!
4. **`calc-doc` / `calc-host` -> `calc-xml::XmlTree` (`calc-xml/src/tree.rs`):**
   - Callers driving `XmlTree` for VBA `CustomXMLPart` (in `calc-host` / `calc-object-model` / `calc-vba`) assume `XmlTree` safely rejects invalid DOM operations (`insert`, `set_text`, `take_out`, `node`) without panicking on invalid node IDs, looping forever on ancestor cycles, or stack-overflowing on deep trees. Currently `XmlTree` does **not** uphold these guarantees (see Finding 6).
5. **`calc-host` / `calc-vba` -> `calc-doc::vba` (`crates/calc-doc/src/vba.rs`):**
   - `calc-doc` treats `vbaProject.bin` as an opaque blob bounded only by `VbaReadPolicy::max_project_bytes` (default 8 MiB) and assumes `calc-vba` / `calcvba-ovba` enforces all internal OVBA CFB/decompression/module/stream limits when parsing it.
6. **`calc-doc` -> `PackageRead` / `PackageWrite` trait implementations (native & wasm32 hosts):**
   - `zip/mod.rs` and `save/mod.rs` assume `PackageRead::size()` is stable across `open()` and `write()`, and that `PackageRead::read_at(offset, buf)` fills the entire `buf` or returns `Err(SourceError)` (verified via `span_crc` check before and during `write_package` at `save/mod.rs:1946,1967`).
   - `save/mod.rs:1930-2011` (`write`) streams directly to `out: &mut dyn PackageWrite`; on mid-write `WriteError::SourceChanged` or `WriteError::Sink`, partial bytes have already been written to `out`, so `calc-doc` assumes host callers write to a temporary file/buffer and atomically rename only on `Ok(SaveReceipt)`.
7. **Workspace / Downstream Builds -> `calc-doc-model` & `calc-verdict` (`serde_json` feature unification):**
   - Both crates assume no crate in the unified Cargo build enables `serde_json/arbitrary_precision` (Finding 13).
8. **`xtask` / Harness -> `calc-verdict` (`verdict.rs`, `witness.rs`):**
   - `calc-verdict::judge` relies on the capture harness (`calc-oracle-excel` / `xtask`) to faithfully populate `EvaluationRecord` / `InstrumentRecord` from the evaluator (not the result publisher) and to record any `SpecialCells` inventory mismatch as a `STAGE_INVENTORY` failure (`verdict.rs:44-45,505-509`).
   - `calc-verdict::WitnessSet` callers (`xtask`, `calc-func` tests) rely on `decode_argument` / `decode_result` / `WitnessSet::decode` to reject malformed or hostile witness inputs without stack overflow or silent `result_index` drop (Finding 9).
