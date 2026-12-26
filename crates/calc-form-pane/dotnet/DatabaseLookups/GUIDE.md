# Database Lookups

Database Lookups is an Excel add-in that fetches values from an Access database, one value per cell or a whole block at once. It goes straight to the right row through the table's index, so a sheet can hold tens of thousands of lookups in a table of millions of rows and still calculate in about a second.

It suits long tables with a key: prices by fund and day, rates by currency and date, readings by meter and hour. The days may have gaps. You can ask for the value of exactly one day, or for the last value on or before it.

## What you need

- 64-bit Excel on Windows. To see which Excel you have, choose File, Account, About Excel.
- Microsoft's Access database engine. Current Microsoft 365 has it. Without it, `DB.INDEX` gives `#VALUE!`, and `DB.LASTERROR` says that the engine is missing.
- A table in an .accdb or .mdb file with a primary key or another index on the fields you look up by.

## Try the sample

1. Put `DatabaseLookups.xll`, `Database Lookups sample.xlsx` and `Prices.accdb` in one folder.
2. Files from the internet are blocked by Windows at first. Right-click the .xll file, choose Properties, tick Unblock and choose OK.
3. Open the .xll file, and enable the add-in when Excel asks. Then open the workbook.

To have the add-in each time Excel starts, choose File, Options, Add-ins. Beside Manage: Excel Add-ins choose Go, then Browse, and pick the .xll file.

## The functions

Start with one cell that names the table and its index. The other functions take that cell.

| Function | What it gives |
| --- | --- |
| `DB.INDEX(file, table, [index], [refresh])` | The cell that the others refer to. Without an index name it uses the primary key. A file name without a folder means the workbook's own folder. |
| `DB.SEEK(from, field, key1, [key2], [key3])` | The field's value in the row with exactly this key, or `#N/A`. |
| `DB.SEEKLAST(from, field, key1, [key2], [key3])` | The value in the last row at or before the last part of the key. Give every part of the key. |
| `DB.GRID(from, field, firsts, seconds, [last])` | A whole block from one array formula: for example funds across and days down. With `last` TRUE it works like `DB.SEEKLAST`. The key must have two parts. |
| `DB.LASTERROR()` | Why the latest function to give `#VALUE!` did so. |

For a table Prices with the primary key Code, Day:

```
B1:  =DB.INDEX("Prices.accdb", "Prices")
B5:  =DB.SEEK($B$1, "Price", "ALDER", DATE(2025,11,3))
B6:  =DB.SEEKLAST($B$1, "Price", "ALDER", DATE(2025,11,30))
```

## One value per cell, one block, or a query?

| | 100,000 values |
| --- | --- |
| One block with `DB.GRID` | 0.06 seconds |
| One lookup per cell with `DB.SEEK` | 0.7 seconds |
| One SQL query per cell | about 29 seconds |

We measured these in Excel on one PC in December 2026, with a table of 2 million rows and Excel calculating on one thread. On 16 threads the lookups per cell took 0.45 seconds and the block the same as before. The last line is worked out from 0.29 ms a query, measured with a trial version. Your times will differ, but the order should not.

- Use `DB.GRID` when the dates and names form a block. It is the fastest.
- Use `DB.SEEK` and `DB.SEEKLAST` when the cells are spread over a layout, or when each has its own key. When one key changes, only the cells that depend on it calculate again.
- Use a query, for instance through Get Data, when you want totals, or rows that you can't name by their key. Avoid a query in every cell.

## Good to know

- **Index order matters.** An index on Code, Day finds a fund's days quickly. An index on Day, Code does not serve `DB.SEEKLAST` for a fund.
- **Compact the database** after loading many rows (in Access: Database Tools, Compact and Repair Database). The rows then lie in the order of the primary key, which made lookups faster in our tests.
- **Changes by others** are not seen by themselves. Change the `refresh` argument, or press Ctrl+Alt+F9.
- **Reading only.** The add-in never changes the database. It closes the file after about ten seconds without a lookup, and when a workbook closes. Until then Access may refuse to compact it.
- **One lookup at a time**, also when Excel calculates on several threads, because the Access engine gets slower on several.

## Where it works

Excel for Windows, 64-bit. The Access engine exists only on Windows, so this version does not work on a Mac, on Linux or in a browser. A version on [CalcDb](https://github.com/DnaCalc/CalcDb), our own engine for Access databases, is planned for those.
