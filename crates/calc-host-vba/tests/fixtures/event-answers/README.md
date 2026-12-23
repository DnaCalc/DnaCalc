# Object identity, event order and object lifetime, as Excel has them

The authored modules here were run in Excel 16.0.20625 (64-bit) on 2026-12-23, and `answers.tsv` holds what
each question gave: the function, its argument if it has one, and the answer (dc-23dqm, dc-2b973). `../../event_answers.rs` runs the same modules in DNA Calc on both
engines and compares. The questions name themselves; `|` stands between two raises of one event.

`VisForm.txt` is the code of a form with one command button, `AskButton`; its design was made in the VBE by
the script that asked, so the test makes the same design. In `ByRefOrder` only the calls that Excel accepts are
kept: a late-bound call that passes a Variant or a Long to a `ByRef ... As Integer` parameter is error 13 there.

The order of the rows matters: `ChartSheets` puts a sheet before the first one, so it stands last of `VisAsk`, as
when Excel was asked. `CommentObject` was part of `MoreObjects` in Excel; it is a question of its own here because
DNA Calc refuses `Range.AddComment`, which would hide the other answers.
