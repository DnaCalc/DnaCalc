// Run against the bundled product worker in Chromium and Firefox (dc-8mc10):
// 1. Both browsers: OPFS FileSystemSyncAccessHandle private C: drive (DefaultFilePath,
//    PathSeparator, CurDir, Open/Print/Line Input/Dir/GetAttr/FileLen, Excel error codes
//    76/68/53, and real persistence across worker termination & restart).
// 2. Chromium (has File System Access API): session mounts from FileSystemFileHandle /
//    FileSystemDirectoryHandle, reverse-mapping to Windows persona paths for
//    Application.GetOpenFilename / GetSaveAsFilename, Cancel -> False, read-only error 75,
//    and writable mount flush back via createWritable().
// 3. Firefox (no File System Access API): OPFS-only path succeeds and GetOpenFilename /
//    GetSaveAsFilename refuse Excel-style (VBA error 1004 + NotAvailableHere ui.filedialog).
return (async function () {
  const decode_tile_event = window.__dnacalcDecodeTile;
  const storeName = "dc8mc10-" + Date.now() + "-" + Math.floor(Math.random() * 1e6);
  const encoder = new TextEncoder();
  const hasFsa =
    typeof window.showOpenFilePicker === "function" &&
    typeof window.showSaveFilePicker === "function" &&
    typeof window.showDirectoryPicker === "function";

  function require(cond, msg) {
    if (!cond) throw new Error(msg);
  }

  async function spawnWorker(opfsParam) {
    const url = new URL("worker.js", window.__dnacalcAssets);
    if (opfsParam) url.searchParams.set("opfs", opfsParam);
    const worker = new Worker(url, { type: "module" });
    const pending = new Map();
    const events = [];
    let requestId = 0;
    let commandId = 0;
    let summary = null;
    let selection = null;
    let resolveStarted, rejectStarted;
    const started = new Promise((res, rej) => {
      resolveStarted = res;
      rejectStarted = rej;
    });

    worker.onmessage = function (event) {
      try {
        if (decode_tile_event && decode_tile_event(event.data) != null) return;
        const msg = JSON.parse(Array.isArray(event.data) ? event.data[0] : event.data);
        if (msg === "Started") {
          resolveStarted();
          return;
        }
        if (msg.Event) {
          events.push(msg.Event);
          return;
        }
        const resp = msg.Reply || msg.Failed;
        if (!resp) return;
        const waiter = pending.get(resp.id);
        if (waiter) {
          pending.delete(resp.id);
          if (msg.Failed) waiter.reject(new Error(resp.message));
          else waiter.resolve(resp.reply);
        }
      } catch (e) {
        rejectStarted(e);
      }
    };
    worker.onerror = function (ev) {
      rejectStarted(new Error(ev.message || "worker error"));
    };

    function send(request, bytes) {
      const id = ++requestId;
      return new Promise((resolve, reject) => {
        pending.set(id, { resolve, reject });
        const text = JSON.stringify({ id, request });
        if (bytes) worker.postMessage([text, bytes], [bytes]);
        else worker.postMessage(text);
      });
    }

    async function refreshSummary() {
      summary = (await send("Summary")).Summary;
      return summary;
    }

    async function command(request, bytes) {
      if (!summary) await refreshSummary();
      const reply = await send(
        {
          Command: {
            session: summary.session,
            id: ++commandId,
            workbook: summary.workbook,
            base_revision: summary.revision,
            source: "path-persona-smoke",
            undo_group: null,
            resolved_selection: selection,
            request,
          },
        },
        bytes
      );
      if (reply.Done) {
        require(reply.Done.outcome.accepted, "worker refused command: " + reply.Done.outcome.error);
        summary = reply.Done.outcome.summary;
        selection = reply.Done.outcome.selection;
      } else {
        await refreshSummary();
      }
      return reply;
    }

    await started;
    await refreshSummary();
    return { worker, send, command, events };
  }

  const vbaModule = [
    "Public Function WriteOpfs() As String",
    "    Dim f As Integer",
    "    f = FreeFile",
    '    Open "C:\\Users\\Browser\\Documents\\opfs-note.txt" For Output As #f',
    '    Print #f, "persisted-in-opfs"',
    "    Close #f",
    '    MkDir "C:\\Users\\Browser\\Documents\\Sub"',
    '    ChDir "C:\\Users\\Browser\\Documents\\Sub"',
    '    WriteOpfs = Application.DefaultFilePath & "|" & Application.PathSeparator & "|" & CurDir & "|" & Dir("C:\\Users\\Browser\\Documents\\*.txt") & "|" & CStr(GetAttr("C:\\Users\\Browser\\Documents\\opfs-note.txt")) & "|" & CStr(FileLen("C:\\Users\\Browser\\Documents\\opfs-note.txt"))',
    "End Function",
    "Public Function ReadOpfs() As String",
    "    Dim f As Integer",
    "    Dim lineText As String",
    "    f = FreeFile",
    '    Open "c:\\users\\browser\\documents\\OPFS-NOTE.TXT" For Input As #f',
    "    Line Input #f, lineText",
    "    Close #f",
    "    ReadOpfs = lineText",
    "End Function",
    "Public Function CheckErrors() As String",
    "    Dim e1 As Long, e2 As Long, e3 As Long",
    "    On Error Resume Next",
    '    Open "Q:\\missing.txt" For Input As #1',
    "    e1 = Err.Number: Err.Clear",
    '    ChDrive "Q"',
    "    e2 = Err.Number: Err.Clear",
    '    Open "C:\\Users\\Browser\\Documents\\nope.txt" For Input As #1',
    "    e3 = Err.Number: Err.Clear",
    '    CheckErrors = CStr(e1) & "|" & CStr(e2) & "|" & CStr(e3)',
    "End Function",
    "Public Function TryOpenPicker() As String",
    "    On Error Resume Next",
    "    Dim v As Variant",
    '    v = Application.GetOpenFilename("CSV,*.csv", , "Pick CSV")',
    '    TryOpenPicker = CStr(Err.Number) & "|" & CStr(VarType(v)) & "|" & CStr(v)',
    "End Function",
    "Public Function TrySavePicker() As String",
    "    On Error Resume Next",
    "    Dim v As Variant",
    '    v = Application.GetSaveAsFilename("out.txt", "Text,*.txt", , "Save Report")',
    '    TrySavePicker = CStr(Err.Number) & "|" & CStr(v)',
    "End Function",
    "Public Function PickReadWriteTrip() As String",
    "    Dim openPath As Variant, cancelled As Variant, savePath As Variant",
    "    Dim lineText As String, roErr As Long",
    '    openPath = Application.GetOpenFilename("CSV,*.csv", , "Pick CSV")',
    '    cancelled = Application.GetOpenFilename("CSV,*.csv", , "Cancel CSV")',
    '    savePath = Application.GetSaveAsFilename("out.txt", "Text,*.txt", , "Save Report")',
    "    Open CStr(openPath) For Input As #1",
    "    Line Input #1, lineText",
    "    Close #1",
    "    On Error Resume Next",
    "    Open CStr(openPath) For Output As #2",
    "    roErr = Err.Number: Err.Clear",
    "    On Error GoTo 0",
    "    Open CStr(savePath) For Output As #3",
    '    Print #3, lineText & "|from-browser"',
    "    Close #3",
    '    PickReadWriteTrip = CStr(openPath) & "|" & CStr(VarType(cancelled)) & "|" & CStr(cancelled) & "|" & CStr(savePath) & "|" & lineText & "|" & CStr(roErr) & "|" & ThisWorkbook.Path',
    "End Function",
    "Public Function ListMountedDir() As String",
    "    Dim firstHit As String, secondHit As String",
    '    firstHit = Dir("C:\\Users\\Browser\\Picked\\3-Folder\\*.txt")',
    "    secondHit = Dir()",
    '    ListMountedDir = firstHit & "|" & secondHit',
    "End Function",
  ].join("\n");

  let w1 = null;
  let w2 = null;
  const scratchDirName = "picker-sim-" + storeName;
  try {
    // Phase A: OPFS FileSystemSyncAccessHandle private C: drive in BOTH Chromium and Firefox.
    w1 = await spawnWorker(storeName);
    const persona = (await w1.send("BrowserPathPersona")).BrowserPathPersona;
    require(persona.opfs_active === true, "OPFS sync handle not active: " + JSON.stringify(persona));
    require(persona.backing === "opfs-sync", "expected opfs-sync backing, got " + persona.backing);
    require(
      persona.default_file_path === "C:\\Users\\Browser\\Documents",
      "unexpected default_file_path: " + persona.default_file_path
    );
    require(
      persona.mounts.length >= 1 && persona.mounts[0].windows_prefix === "C:\\",
      "expected private C:\\ mount"
    );

    await w1.command({
      LoadVbaProject: {
        modules: [{ name: "Module1", source: vbaModule, target: "Standard" }],
        max_steps: 500000,
      },
    });
    const wrote = (await w1.command({ RunVbaProcedure: { procedure: "Module1.WriteOpfs" } })).VbaRun;
    require(
      wrote.outcome.Success &&
        wrote.outcome.Success.value ===
          "C:\\Users\\Browser\\Documents|\\|C:\\Users\\Browser\\Documents\\Sub|opfs-note.txt|32|19",
      "WriteOpfs mismatch: " + JSON.stringify(wrote)
    );
    const errs = (await w1.command({ RunVbaProcedure: { procedure: "Module1.CheckErrors" } })).VbaRun;
    require(
      errs.outcome.Success && errs.outcome.Success.value === "76|68|53",
      "CheckErrors mismatch: " + JSON.stringify(errs)
    );

    // Close and terminate Worker 1, then verify the real OPFS file has persisted bytes.
    await w1.command("CloseBrowserStorage");
    w1.worker.terminate();
    w1 = null;

    const opfsRoot = await navigator.storage.getDirectory();
    const dnacalcDir = await opfsRoot.getDirectoryHandle("dnacalc");
    const storeFile = await (await dnacalcDir.getFileHandle(storeName + ".store")).getFile();
    require(storeFile.size > 12, "OPFS store file was empty after synchronous flush");

    // Spawn Worker 2 on the same OPFS store and read the file back via VBA.
    w2 = await spawnWorker(storeName);
    await w2.command({
      LoadVbaProject: {
        modules: [{ name: "Module1", source: vbaModule, target: "Standard" }],
        max_steps: 500000,
      },
    });
    const readBack = (await w2.command({ RunVbaProcedure: { procedure: "Module1.ReadOpfs" } })).VbaRun;
    require(
      readBack.outcome.Success && readBack.outcome.Success.value === "persisted-in-opfs",
      "OPFS persistence readBack mismatch: " + JSON.stringify(readBack)
    );

    // Unanswered picker must refuse Excel-style (NotAvailableHere ui.filedialog) in BOTH browsers.
    const refusedOpen = (await w2.command({ RunVbaProcedure: { procedure: "Module1.TryOpenPicker" } })).VbaRun;
    require(
      refusedOpen.outcome.NotAvailableHere &&
        refusedOpen.outcome.NotAvailableHere.capability === "ui.filedialog" &&
        refusedOpen.outcome.NotAvailableHere.member === "_Application.GetOpenFilename",
      "expected NotAvailableHere(ui.filedialog) for GetOpenFilename: " + JSON.stringify(refusedOpen)
    );
    const refusedSave = (await w2.command({ RunVbaProcedure: { procedure: "Module1.TrySavePicker" } })).VbaRun;
    require(
      refusedSave.outcome.NotAvailableHere &&
        refusedSave.outcome.NotAvailableHere.capability === "ui.filedialog" &&
        refusedSave.outcome.NotAvailableHere.member === "_Application.GetSaveAsFilename",
      "expected NotAvailableHere(ui.filedialog) for GetSaveAsFilename: " + JSON.stringify(refusedSave)
    );

    if (!hasFsa) {
      // Phase B (Firefox): OPFS-only path + Excel-style refusal proven.
      await w2.command("CloseBrowserStorage");
      w2.worker.terminate();
      w2 = null;
      return {
        browser_mode: "opfs-only",
        has_fsa: false,
        opfs_active: true,
        opfs_store_bytes: storeFile.size,
        persisted: readBack.outcome.Success.value,
        refusal: refusedOpen.outcome.NotAvailableHere.capability,
      };
    }

    // Phase B (Chromium): File System Access API session mounts, reverse-mapping & writeback.
    const simDir = await opfsRoot.getDirectoryHandle(scratchDirName, { create: true });
    const openHandle = await simDir.getFileHandle("input.csv", { create: true });
    {
      const writable = await openHandle.createWritable();
      await writable.write(encoder.encode("alpha,42\r\n"));
      await writable.close();
    }
    const saveHandle = await simDir.getFileHandle("out.txt", { create: true });
    const folderHandle = await simDir.getDirectoryHandle("Folder", { create: true });
    for (const [fname, body] of [
      ["zeta.txt", "z"],
      ["alpha.txt", "a"],
    ]) {
      const fh = await folderHandle.getFileHandle(fname, { create: true });
      const writable = await fh.createWritable();
      await writable.write(encoder.encode(body));
      await writable.close();
    }

    const openBytes = Array.from(new Uint8Array(await (await openHandle.getFile()).arrayBuffer()));
    const mountedOpen = (
      await w2.command({
        MountSessionFiles: {
          mount_id: "fsa-open-1",
          label: null,
          access: "Read",
          files: [{ relative_path: "input.csv", bytes: openBytes }],
          workbook_file: "book.xlsm",
          dialog: { kind: "Open", title: "Pick CSV", picked_file: "input.csv" },
        },
      })
    ).SessionMounted;
    require(
      mountedOpen.picked_windows_path === "C:\\Users\\Browser\\Picked\\1\\input.csv",
      "open mount reverse-map mismatch: " + JSON.stringify(mountedOpen)
    );

    await w2.command({
      RegisterFileDialogCancel: { kind: "Open", title: "Cancel CSV" },
    });

    const mountedSave = (
      await w2.command({
        MountSessionFiles: {
          mount_id: "fsa-save-1",
          label: null,
          access: "ReadWrite",
          files: [{ relative_path: "out.txt", bytes: [] }],
          workbook_file: null,
          dialog: { kind: "Save", title: "Save Report", picked_file: "out.txt" },
        },
      })
    ).SessionMounted;
    require(
      mountedSave.picked_windows_path === "C:\\Users\\Browser\\Picked\\2\\out.txt",
      "save mount reverse-map mismatch: " + JSON.stringify(mountedSave)
    );

    const dirFiles = [];
    for await (const [name, handle] of folderHandle.entries()) {
      if (handle.kind === "file") {
        const bytes = Array.from(new Uint8Array(await (await handle.getFile()).arrayBuffer()));
        dirFiles.push({ relative_path: name, bytes });
      }
    }
    const mountedDir = (
      await w2.command({
        MountSessionFiles: {
          mount_id: "fsa-dir-1",
          label: "Folder",
          access: "Read",
          files: dirFiles,
          workbook_file: null,
          dialog: null,
        },
      })
    ).SessionMounted;
    require(
      mountedDir.mount.windows_prefix === "C:\\Users\\Browser\\Picked\\3-Folder",
      "folder mount prefix mismatch: " + JSON.stringify(mountedDir)
    );

    const trip = (await w2.command({ RunVbaProcedure: { procedure: "Module1.PickReadWriteTrip" } })).VbaRun;
    require(
      trip.outcome.Success &&
        trip.outcome.Success.value ===
          "C:\\Users\\Browser\\Picked\\1\\input.csv|11|False|C:\\Users\\Browser\\Picked\\2\\out.txt|alpha,42|75|C:\\Users\\Browser\\Picked\\1",
      "PickReadWriteTrip mismatch: " + JSON.stringify(trip)
    );
    require(trip.mount_writes === 1, "expected 1 pending mount write, got " + trip.mount_writes);

    const writes = (await w2.command("TakeMountWrites")).MountWrites;
    require(writes.length === 1 && writes[0].mount_id === "fsa-save-1", "TakeMountWrites mismatch");
    {
      const writable = await saveHandle.createWritable();
      await writable.write(new Uint8Array(writes[0].bytes));
      await writable.close();
    }
    const savedText = await (await saveHandle.getFile()).text();
    require(savedText === "alpha,42|from-browser\r\n", "saved handle text mismatch: " + JSON.stringify(savedText));

    const listing = (await w2.command({ RunVbaProcedure: { procedure: "Module1.ListMountedDir" } })).VbaRun;
    require(
      listing.outcome.Success && listing.outcome.Success.value === "alpha.txt|zeta.txt",
      "ListMountedDir NTFS order mismatch: " + JSON.stringify(listing)
    );

    await w2.command("CloseBrowserStorage");
    w2.worker.terminate();
    w2 = null;

    return {
      browser_mode: "opfs+fsa",
      has_fsa: true,
      opfs_active: true,
      opfs_store_bytes: storeFile.size,
      persisted: readBack.outcome.Success.value,
      picked_open: mountedOpen.picked_windows_path,
      picked_save: mountedSave.picked_windows_path,
      saved_text: savedText,
      dir_order: listing.outcome.Success.value,
    };
  } finally {
    if (w1) w1.worker.terminate();
    if (w2) w2.worker.terminate();
    try {
      const root = await navigator.storage.getDirectory();
      try {
        const dir = await root.getDirectoryHandle("dnacalc");
        await dir.removeEntry(storeName + ".store");
      } catch (_) {}
      try {
        await root.removeEntry(scratchDirName, { recursive: true });
      } catch (_) {}
    } catch (_) {}
  }
})();
