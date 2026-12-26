# Rust COM projection for the native host

`calc-com-host` exposes the shared [object model](../../docs/architecture/OBJECT_MODEL.md)
to COM clients on 64-bit and 32-bit Windows. The feature `xll` (the default) adds XLL and RTD add-ins and is 64-bit only. `WM_GETOBJECT` / `OBJID_NATIVEOM` returns the Window object;
`Window.Application` reaches the application's supplied model. The projection implements
COM identity, Automation conversion and the COM-owned Office services in Rust.

`build.rs` generates complete vtables from `calc-object-model/descriptor/*.json`.
Every advertised interface has all its described slots. Early-bound slots and
`IDispatch::Invoke` decode to the same `Call`, including named arguments, optional
arguments and `VT_BYREF`. `GetTypeInfo` uses private in-memory type information built
from the descriptor with `CreateTypeLib2`; a Range's type name is `Range`.

The application creates `Projection::new(hwnd, host)` and supplies its semantics with
`bind_model(Rc<dyn ObjectModel>)` before activating add-ins. OneCalc uses
`profile::values_only::ValuesOnly` over the XLL application services. Its workbook
operations, including Caller and ThisCell, return Excel error 1004 with
"needs a workbook: open in DNA Calc" on both COM routes. The full workbook profile
is `WorkbookAutomation`; the projection holds no workbook state. The projection's
`EventSource` delivers descriptor events through per-source connection points,
snapshotting subscriptions before invoking handlers.

The Rust Office composition owns COMAddIns/COMAddIn connections, module leases,
bounded CommandBars and controls, AutomationSecurity and ribbon callbacks. The Rust
RTD client keeps the existing topic/declaration ledger and calls `IRtdServer` through
typed interfaces; its update sink uses the free-threaded marshaler. Ordinary object
calls stay on the owning STA (`RPC_E_WRONG_THREAD` elsewhere); retained objects
disconnect when the projection is dropped (`CO_E_OBJNOTCONNECTED`).

The native controls exercise real vtables and IDispatch:

```powershell
cargo test --locked -p calc-com-host -- --test-threads=1
```

Windows cross-compilation and linking on Linux do not execute those controls. First Windows
run 2026-11-14: these 29 tests pass, calcvba-udf 20/20 and X19 4/4 match Excel through DNA
Calc's page (codex-runs/om-acceptance-20261114/REPORT.md); the Excel-DNA and xlOil AppEvents
page comparison has not run yet. Unsupported members return the descriptor-named 1004 refusal and record
it through the supplied model; they do not read cached workbook answers.

## Add-ins made with NetOffice and VSTO

**NetOffice** add-ins are ordinary COM add-ins, and NetOffice gets real COM objects from us. Its own seven Excel samples are part of the test corpus, on
Windows only. Nothing of theirs is in this repository: `migration/netoffice/build.py FOLDER` fetches one commit and builds it.

```powershell
python migration/netoffice/build.py C:\work\netoffice
$env:NETOFFICE_BUILD = "C:\work\netoffice"     # and $env:ADDIN = part of one ProgID, to run only that one
cargo test -p calc-com-host --test addins -- --ignored --nocapture
```

The test registers each sample for this user while it runs, with LoadBehavior 0 so that Excel doesn't load it, and stops when the key is there already. It
connects the sample, presses every button of its ribbon, closes and prints the message boxes, and disconnects it. The boxes
do show, so on a computer that someone is using run it on a private desktop (`tools/excel-session/on-private-desktop.ps1`).

**VSTO** add-ins have a `Manifest` value in their key and no class of their own. `office/vsto.rs` does what Microsoft documents for a host
("IManagedAddin interface" in the unmanaged API reference): it makes Microsoft's loader and gives it the manifest and our Application.
The loader has to be installed (Microsoft's
"Visual Studio 2010 Tools for Office Runtime"; Office brings it), and it decides itself whether it trusts the add-in. Once it has loaded the
add-in it offers `IDTExtensibility2`, which we call as for any COM add-in. The documentation doesn't say how the host gets the ribbon and task panes.
The loader answers for both through `IServiceProvider` with an empty service id. To try one (only a button named in
`VSTO_PRESS` is pressed, and then cells A1 to A4 are printed):

```powershell
migration\vsto-sample\build.ps1          # our own sample: signs, builds and registers it. -Remove takes all of it away again
$env:VSTO_ADDIN = "DnaCalcVstoSample"     # or another key under Software\Microsoft\Office\Excel\Addins
$env:VSTO_PRESS = "Write to cell"         # or "Show pane", "Show message"
cargo test -p calc-com-host --test addins vsto -- --ignored --nocapture
```

On 26 December 2026 all seven samples passed on Windows, and three VSTO add-ins started there, with their buttons and labels. Our
own sample was also tried in the app's window: it loads from the Add-ins window, its tab shows, its buttons write to cells and show a message, and its
task pane shows its Windows Forms controls, which read a cell and hear each change of the sheet. Microsoft's Data Streamer loads there too, its
buttons are on, and Connect a Device lists the computer's serial ports; connecting one was not tried. An exception that an add-in leaves
uncaught on a thread of its own ends the program, as .NET always does, so a member that such a thread may call should not be missing.

With `DNACALC_ADDIN_LOG` naming a file, DNA Calc writes there what the add-ins ask and are told: calls, refusals, events, and the ribbon's
questions with the add-in's answers. Start there when an add-in loads and its buttons stay grey.

What an add-in hears of workbooks follows Excel 16.0.20729 (dc-r2cxw). At the program's start: OnConnection, OnAddInsUpdate, GetCustomUI,
OnStartupComplete, then WorkbookOpen, WorkbookActivate and WindowActivate for a file, and nothing for an empty first workbook. Ctrl+N, Workbooks.Add and
opening a file: NewWorkbook or WorkbookOpen with the new workbook already active, WindowDeactivate and WorkbookDeactivate of the one left, WorkbookActivate,
WindowActivate. One difference is left: when a file takes the place of the unused first workbook, Excel tells that Book1 is left, and DNA Calc doesn't.

Off Windows neither runs: [why, and what it would take](../../docs/architecture/WINDOWS_COMPATIBILITY.md#netoffice-and-vsto-on-windows-only-until-someone-asks).

## In the client's own process

`in_process` is what the exported functions of `dnacalc.dll` do (dc-nqe35): a class factory whose every
`CreateInstance` makes an application, which ends when `Projection::when_unused` says that no client holds an
object of it any more. `registration` writes and removes the per-user keys, for the library and for the program.

## Desktop Automation

Start `dna-calc-desktop.exe --automation` to publish the running Application. A client
can call `GetActiveObject` with CLSID `{B363DB86-B412-4C60-91F2-9D538F75BB65}` on the
same Windows desktop. The desktop also publishes its current workbook under a file moniker
when a native open or save gives it an absolute local-drive path. Application identity is
shared with the in-process projection. The desktop revokes both registrations on exit.

For ProgID-based clients and cold activation, a Windows user can opt in by setting these
default string values under `HKEY_CURRENT_USER\Software\Classes`:

| Key | Default string |
| --- | --- |
| `DnaCalc.Application\CLSID` | `{B363DB86-B412-4C60-91F2-9D538F75BB65}` |
| `CLSID\{B363DB86-B412-4C60-91F2-9D538F75BB65}\LocalServer32` | Absolute path to `dna-calc-desktop.exe`, in double quotes |
| `CLSID\{B363DB86-B412-4C60-91F2-9D538F75BB65}\ProgID` | `DnaCalc.Application` |

This enables `GetObject(, "DnaCalc.Application")` and `CreateObject("DnaCalc.Application")`
for late-bound clients. COM passes `-Embedding` when it starts the desktop. The server
uses the visible window's lifetime and answers requests on its original STA.

External clients use the system `IDispatch` proxy and the descriptor's dispatch type
information. To advise an Application event sink, call
`IConnectionPointContainer::FindConnectionPoint(IID_IDispatch)` and supply the sink's
`IDispatch`. It receives the same AppEvents DISPIDs and argument order as the add-in
connection point. Clients unadvise and release their references when finished.
Native Windows acceptance and dedicated dual-interface marshaling remain tracked in
dc-17spk.2. See [the Windows queue](../../docs/plan/windows-queue.md#dc-17spk2-desktop-automation).

## Linux in-process projection (dc-17spk.14, first slice)

`sysv` (Linux x86_64 only) gives C/C++ callers in the same process raw `IUnknown`/`IDispatch`
pointers over the one object model: SysV `#[repr(C)]` `VARIANT`/`EXCEPINFO`/BSTR, late-bound
`GetIDsOfNames`/`Invoke` through the same descriptor lookup and `arguments::bind` as Windows,
wrapper counting (`live_wrappers`). Early-bound calls run through descriptor-generated SysV vtable thunks (by-value VARIANTs on the stack, `generate.rs` `class_sysv`). IConnectionPointContainer/IConnectionPoint and `EventSource` deliver events (with synchronous ByRef Cancel) to C sinks. SAFEARRAY(VARIANT) rank 1 and 2 cross both ways (`sys_safe_array_destroy`). A client's own IDispatch argument is held for the call (`Foreign` handle). Not yet:
class table activation, CalcVBA early binding. `tests/fixtures/sysv/client.c` is the gcc client.
