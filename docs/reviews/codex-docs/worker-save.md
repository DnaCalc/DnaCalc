# After a worker's save is refused, its cleanup can prevent the owner from saving the edit

**High when a worker closes after a failed save.** The old file survives, but the unsaved edit becomes inaccessible through the original workbook. Python and C# on Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Install the release wheel or use a new .NET 10 console project with DnaCalc.Excel and both release packages available locally. Follow `docs/guide/libraries/python.md` or `csharp.md`. Run [worker-save.py](cases/worker-save.py) with `python3 worker-save.py` or [WorkerSave.cs](cases/WorkerSave.cs) as Program.cs with `dotnet run`.
2. On the main thread create an engine and a workbook. Save 100 in A1. Change A1 to 250.
3. Have one worker try to save. After the refusal, let it close the workbook. Wait for it to finish before doing anything else on the main thread.
4. Retry the save on the main thread and reopen the file in a new engine. Compare with two fresh runs, one skipping worker cleanup and one closing the engine instead.

| Worker action after refusal | Main thread retry | Reopened A1 |
|---|---|---:|
| No cleanup | Succeeds | 250 |
| Close workbook | the workbook is closed | 100 |
| Close or dispose engine | the engine is closed | 100 |

**Observed** — Every worker save reports `an engine works only on the thread that made it`. Both cleanup calls return normally. No two library operations overlap.

**Expected** — The shared library README says “From another thread each call is refused.” That would leave the workbook available to the owner in all three cases. Readers need to know that even cleanup in a worker's error handler can invalidate the owner's workbook. Keep closing and disposal on the creating thread and wait until the edit has been saved.

**Reproduction** — 2/2 fresh directories per language. Each directory used new workbooks and engines for all three cases. The retry without worker cleanup saved 250 in all four controls.
