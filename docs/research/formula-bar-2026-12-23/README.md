# What Excel shows on F2, and what typing in a percent cell gives (dc-7xbin, dc-r6b20)

Asked of Excel 16.0.20625 on 22 and 23 December 2026 by typing into its own grid; the F2 text is read from the cell's
editor. Windows region en-ZA: short date yyyy/MM/dd, long time HH:mm:ss, currency R. Office language English (US).

The thousands sign was asked two ways: `space` is Excel with the region's own separators, `,` is Excel with "Use system
separators" off. The region's sign is a no-break space, but Excel turns it into a plain space: FIXED writes a plain space,
`1 234` typed with a plain space is a number, and typed with a no-break space it is text.

- `f2.tsv`: value and format, what the cell shows, what F2 shows, and what Enter without a change leaves.
- `f2-more.tsv`: the same for half seconds, fractions, text, TRUE and FALSE, more date patterns and more numbers.
- `f2-small.tsv`: the same for very small and very large numbers.
- `typed-percent.tsv`: what is typed in percent and other cells, with automatic percent entry on and off.
- `typed-percent-editor.tsv`: the editor's text after each character, in an empty cell and in one that holds 0.25, with digits
  of other scripts too.
- `pasted-percent.tsv`: the same kind of text pasted as a column.

## Findings: F2

- A date or time format shows the region's short date, two spaces and the long time, whatever the format's own pattern.
  The time is left out when it is midnight and the format has no time in it. The date is left out when the value is
  below 1 and the format has only a time. A negative value or one past 9999/12/31 shows as a number.
- The time is rounded to the nearest second, but the day is not carried: 46024.999999 shows as 2026/01/03 in the cell and
  as `2026/01/02  00:00:00` on F2, and Enter leaves 46024.
- 0 to 1 in a date format shows `1900/01/00`, which Enter turns into text.
- `0%` and the like show the value times 100 with up to 15 digits and `%`. `General%` and `0.0"%"` show the bare number.
- Any other number shows 15 digits without its format, so Enter turns 1/3 into 0.333333333333333.
- A number in a Text cell becomes text on Enter.
- A fraction shows as its number (0.5). A mix such as `# ?/?%` shows the bare number, not a percentage.
- Text shows as it is, with `'` in front only when the cell has one as its prefix or the text itself starts with one. Enter
  reads the text again: `5` becomes 5, `TRUE` a Boolean, `=no` a formula. In a Text cell it stays, and TRUE becomes text.
  A `%` is never added when the entry starts from F2.
- A number is written out when that takes at most 21 characters, not counting a minus sign, else it has the E form: 1E-19 and
  1E+20 are written out, 1.5E-19, 1.23456789012345E-06 and 1E+21 are not. For a percentage the rule counts value times 100
  without its `%`. After Enter an E-form entry gives the cell the format 0.00E+00. (`f2-small.tsv`)
- Enter can change the number format too (column `format after`).

## Findings: typing in a percent cell, automatic percent entry on (Excel's default)

- 5 is 5%, 0.5 is 0.5%, 1/2 is 0.5%, but .5 is 50%.
- The `%` goes behind text as well: `5-` becomes the text `5-%` and `1:30` the text `1:30%`. `-5-` and `+5-` are refused with
  a message. In a cell without a percent format `-5-` is -5, `+5-` is 5 and `5-` is text.
- An entry that starts with `=`, `(`, `'`, a letter or a space gets no `%`: `(5)` is -500%.
- With the option off, 5 is 500%, 1/2 is 0.5 with a fraction format, and 1:30 a time.
- Pasted text never gets a `%`: 5 is 500%.
- The `%` appears with the first digit (`5%`), also after a sign (`-` then `-5%`), and stays behind the cursor: `1/2%`. Typing
  `%` yourself does not double it. It does not appear when the entry starts with `.`, `=`, `(`, `'`, a letter, a space or `--`.
- What the cell held makes no difference. A refused entry leaves the old value.
- Arabic-Indic and Devanagari digits count as digits (`٥` is 5%, and in a General cell 5 with the format [$-2000401]0).
  Full-width digits get the `%` in the editor but the entry is text.
- `-1:30` is a formula over rows 1 to 30, hence #SPILL!. The text of the refusal message could not be read.

## Findings: deleting the automatic %

Excel 16.0.20625, 2026-12-23, `percent-delete.tsv`: 105 rows, keys in the cell editor. `{Del}` is Delete, `{BS}` Backspace, `{F2}` Edit
mode, `{L}` `{R}` `{H}` `{End}` the cursor keys.

- After typing `5` the cursor stands before the `%`, so Delete takes the `%` away: `5` is then 5 (500%). Digits typed after that bring no new
  `%`: `5`, Delete, `6` is 56 (5600%).
- Backspace takes the digit and leaves `%`. Enter then stores the text `%`. Typing `6` gives `6%`. A second Backspace does nothing; Delete
  empties the editor, and a digit typed after that gets no `%`.
- A `%` typed by hand puts the cursor behind it: Backspace takes the `%`, Delete does nothing.
- `-5`, Backspace leaves `-%`, which Enter refuses with a message; the old value stays.
- Editing an existing 25%: Backspace at the end leaves `25`, which is 2500%. No new `%` comes.
- Backspace in Ready mode opens an empty editor, and `5` typed there gets no `%` (500%). Delete in Ready mode clears the cell, and `5` is then 5%.
