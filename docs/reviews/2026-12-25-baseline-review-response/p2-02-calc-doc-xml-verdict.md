# Answers to p2-02-calc-doc-xml-verdict

The review's report: [p2-02-calc-doc-xml-verdict.md](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md). The numbers count its findings from the top.

## 02-01 Unchecked `u64` Addition on Untrusted ZIP64 EOCD Size Causes Debug Panic and Release Length-Check Bypass

Review: high, [line 19](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L19). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The length is compared by subtraction, so no number can overflow it. A wrong length was no way past another check, but it stopped a debug build.

Test: `a_zip64_end_record_of_an_impossible_length_is_refused`.

## 02-02 Unbounded `spinCount` (`u32::MAX` = 4.29B SHA-512 Rounds) in `PasswordHash::matches` and 10M-Round Unoptimized SHA-1 CPU DoS in Agile Encryption

Review: high, [line 44](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L44). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A sheet's or workbook's password with more than 10,000,000 rounds, the most the format allows, now never matches and is not tried. The limit of an encrypted file was that number already. It stays, because a file that keeps to the format may use it, and the work starts only when a person types a password.

Test: `a_hash_of_any_text_stays_inside_its_attributes_and_too_many_rounds_are_refused`.

## 02-03 Unescaped XML Interpolation in `PasswordHash::attributes()` Enables XML Injection / Corrupt Worksheet Output on Save

Review: high, [line 62](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L62). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

All four texts are written as attribute values.

Test: `a_hash_of_any_text_stays_inside_its_attributes_and_too_many_rounds_are_refused`.

## 02-04 Raw String-Search XML Splicing in `save/array_metadata.rs` Panics and Emits Malformed XML / Illegal ZIP Paths

Review: high, [line 84](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L84). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Before it is edited, a part is written in one plain spelling: no comments, double quotes, no `<` or `>` inside a value, no space in an end tag. A part that is not well formed refuses the save. Addresses go into the relationships with every character escaped.

Test: `a_part_in_an_unusual_spelling_is_edited_where_it_should_be`.

## 02-05 Unchecked `u32` Arithmetic Overflow in Structural Save on Untrusted DrawingML & VML Anchor Coordinates

Review: high, [line 107](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L107). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A corner past the last row or column stays as the file has it. Nothing is added to it.

Test: `a_drawing_anchored_past_the_sheet_is_moved_without_overflow`.

## 02-06 `XmlTree::insert` Lacks Cycle and Depth Checks (Infinite Loop / Stack Overflow) and Emits Malformed XML on Re-Binding / Comments / PIs

Review: high, [line 126](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L126). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The object model already refused these inserts before they reached the tree. The tree now refuses them itself: a node inside itself, elements deeper than a document may be read (256), and two attributes of one name. A prefix that means something else at the new place is declared again, and comments and instructions keep to what XML allows.

## 02-07 Irregular-Archive Full-Package Eager Decompression & Double Rebuild at `open()` Time Enables 4 GiB Memory DoS from ~100 KB ZIPs

Review: high, [line 142](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L142). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Many entries that are each too small for the check of their own ratio are now held to the ratio together, so the review's 100 KB file is refused before it is unpacked. An irregular archive is still rebuilt, twice if its names differ in case too. The size limits hold for both.

Test: `many_parts_that_together_expand_beyond_the_ratio_are_refused`.

## 02-08 Unchecked `count as usize * 2` Multiplication Overflow on 32-bit (`wasm32`) in XLSB Table Column Preservation

Review: medium, [line 155](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L155). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The size is worked out with checked arithmetic. A count that does not fit leaves the plain record to be written.

## 02-09 Unbounded Recursion via Nested `"array:..."` Strings and Lenient Decode in `calc-verdict/src/witness.rs`

Review: medium, [line 184](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L184). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

`"array:"` inside an array is refused, so a text no longer nests past the JSON reader's own limit. The other two parts stay as they are: `calc-verdict` is a tool of ours that reads files our own runs wrote.

## 02-10 Eager Record-Stream & Formula-Stack Memory Amplification (12–64×) in XLSB and BIFF Parsers

Review: medium, [line 197](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L197). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Reading stops at a number of records that no real sheet reaches, and all the text on the formula stack counts towards the limit.

## 02-11 Plaintext Password/Key Retention Without Zeroization and `OpenPolicy::xml` Bypass in `encryption.rs`

Review: medium, [line 210](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L210). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The caller's XML limits now hold for `EncryptionInfo` too. The password and key stay in memory while the workbook is open, because Save needs them, and the workbook itself stands beside them unencrypted. Clearing the memory afterwards would protect little.

## 02-12 `u64` to `usize` Truncation Before `.min(CHUNK)` in `zip::each_chunk` Risks Infinite Loop on 32-bit Targets

Review: low, [line 222](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L222). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The smaller number is taken in 64 bits before it becomes a `usize`.

## 02-13 Unchecked `serde_json/arbitrary_precision` Feature-Unification Hazard in `calc-doc-model` and `calc-verdict`

Review: low, [line 247](../2026-12-25-baseline-review/pass2/p2-02-calc-doc-xml-verdict.md#L247). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Both readers recognise the object that `serde_json` makes with that feature and take it as the number it is. Nothing we build turns the feature on.
