# Retrying a failed What-if forecast fills the workbook with unused sheets

**Medium · dead end and unwanted saved changes.** A planner with a risk register gets a naming error and no forecast. What-if chooses the name itself. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [tworate18y.xlsx](cases/tworate18y.xlsx) in a fresh session. The Uncertainty sheet has an ordinary table also named Uncertainty. It lists Late and Returns, with a reserve of 1,650. On Orders select B2.
2. Open What-if. If the initial choices appear, accept the proposed inputs with Explore. Select **4 How sure?** and click **Give each input a range**.
3. Read the message at the bottom. The button is still offered. Click it once more. Switch to Grid and inspect the sheet tabs. Select B2 on Uncertainty (2).
4. Save As. Open [the saved file](cases/retry18q.xlsx) in a fresh session and repeat the check on Orders → What-if → How sure?

**Observed.** The status bar says [“The name already exists. Enter a unique name.”](cases/warn18p.png) There is no field to enter one. The two attempts add [Uncertainty (2) and Uncertainty (3)](cases/onetab18p.png). Both contain [proposed ranges and live formulas](cases/tworange18p.png). The original table remains the only table in the file. The extra sheets survive reopening, but [What-if still treats every input as certain](cases/readunc18q.png). The original reserve and balance stayed intact.

**Expected.** The button promises an ordinary table that What-if can use. If the name is unavailable, the message should identify the conflicting table and leave the workbook unchanged. Otherwise a user may keep accepting the same offer and accumulating unused sheets.

**Frequency.** 2/2 fresh opens through retry, saving and reopening. Two Undos removed the two extra sheets one at a time. Two Redos brought both back.

**Control.** In another fresh run I selected A2 on Uncertainty and used Table Design to rename the existing table to `Risks`. The worksheet kept its name. The first click created one new sheet and a second table. [The forecast worked after reopening](cases/readunc18c.png).
