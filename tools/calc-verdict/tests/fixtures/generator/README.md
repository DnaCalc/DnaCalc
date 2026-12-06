# Generator input fixtures

These 39 batches freeze the reviewed dnacalc-gen/1 input language. The Python reference uses the standard library. Run commands from this directory.

- `python3 gen2.py recipes/pilot.gen` lists batch lengths and identities. Append a batch name and inclusive index range to print its argument tokens.
- `python3 golden.py 4` regenerates both JSON files from the six recipe files. Check changes against the specification. Hashes cover generator inputs. The golden argument stream is the comma-joined argument tokens of call zero followed by LF; text is UTF-16 hex.
- `python3 verify_golden.py` checks indexed vectors and first-chunk hashes against the fixtures.
- `python3 check2.py` exercises independent expansions, invalid recipes, the signed-zero cache case and the unsigned 64-bit index limit.
- `python3 full_check.py` compares every index against nested loops on ten batches and checks decimal construction independently.

`SPEC-NOTES.md` describes the grammar and arithmetic. Some examples deliberately repeat invocations. Their golden hashes describe expansion; admission also requires the distinct-invocation check. No Excel answers are present.
