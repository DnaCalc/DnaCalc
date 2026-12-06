# Generator input fixtures

These 39 batches freeze the reviewed dnacalc-gen/1 input language. The Python reference uses the standard library. Run commands from this directory.

- `python3 gen2.py recipes/pilot.gen` lists batch lengths and identities. Append a batch name and inclusive index range to print its argument tokens.
- `python3 golden.py 4` regenerates both JSON files from the six recipe files. Check changes against the specification. Hashes cover generator inputs. The golden argument stream is the comma-joined argument tokens of call zero followed by LF; text is UTF-16 hex.
- `python3 verify_golden.py` checks indexed vectors and first-chunk hashes against the fixtures.
- `python3 check2.py` exercises independent expansions, invalid recipes, the signed-zero cache case and the unsigned 64-bit index limit.
- `python3 full_check.py` compares every index against nested loops on ten batches and checks decimal construction independently.

`SPEC-NOTES.md` describes the grammar and arithmetic. Some examples deliberately repeat invocations. Their golden hashes describe the full expansion, including repeats. No Excel answers are present.

The Rust entry point is `cargo xtask fuzz batch expand <file> [--batch NAME] [--func NAME] [--index A..B] [--check] [--hash]`.
Indices in the command are inclusive. Without a range it lists calls. The hash option scans all inputs of the selected calls.
The intended check reports total rows and distinct typed invocations together. Repeated inputs are valid in an exhaustive claim.

Four reviewed fixtures contain repeated inputs in exhaustive batches. Counts are per function call.

| Batch | Rows | Distinct |
|---|---:|---:|
| `kinds/walks` (synthetic F) | 13,545 | 8,901 |
| `binom.dist/p-edges` (BINOM.DIST and BINOMDIST each) | 972,918 | 865,654 |
| `pmt/typed-loans` | 384,000 | 372,480 |
| `text/number-formats` | 24,456 | 24,420 |

Run `cargo test -p calc-verdict --test generator` for the 39 recipe identities, 422 indexed vectors and refusal suite.
Add `--features generator-conformance` to check first-chunk and full-stream SHA-256 for all 55 calls. They expand 35,057,762 rows into 63,244,238 invocations including sibling functions.
The same tests run on wasm32 using wasm-bindgen-test-runner.

Lengths and indices use unsigned 64-bit integers. Rust accepts signed 128-bit endpoints for `randint`, `around` and decimal exponent ranges. Stratum counts can exceed the largest index, and a positive grid step can exceed the entire grid. Eleven supplemental recipes exercise those cases in 39 reference vectors. The Python model also accepts static endpoints beyond the signed 128-bit range.
