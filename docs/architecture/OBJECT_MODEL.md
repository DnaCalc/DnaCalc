# The Excel object model: one model, every route

Owner direction 2026-11-13: one uniform, full COM object model, written in Rust and done right from the start.
Add-in work implements members of that model in priority order; it never builds a separate facade. No C++
(AGENTS.md, Language). This note is the design. It implements the pro-10 answer 14 plan (one descriptor, one
semantic owner, projections that only translate; `review-2026-11/pro/14-object-model-and-js-answer.md` 1.1,
3.1-3.5, 6) with the corrections of its harvest (`pro/harvest/14-harvest.md` findings 1 and 6), and the crate
SYNTHESIS.md planned (`calc-object-model`: "descriptor model, generated interfaces and adapters, Range
handles"). It widens bead dc-1nbp.5 (14.d), which asked for this note.

## 1. What was there (2026-11-13), and what replaces it

Four hand-written member tables, none generated, none shared:

| Table | Where | Replaced by |
|---|---|---|
| COM facade for add-ins: Excel IIDs, hand-filled vtables, a `_wcsicmp` DISPID chain, member semantics in C++ (Address, Union, Count, Rows/Columns, Workbook name) | `calc-com-host/src/projection.cpp` | the descriptor (section 3), the Rust COM projection (section 6), member semantics in profiles (section 5) |
| Office objects (COMAddIns, CommandBars, ribbon) | `calc-com-host/src/projection-office.h` | Office members of the descriptor; semantics in `calc-com-host` (Rust) |
| RTD client and update sink | `calc-com-host/src/rtd.cpp` | Rust (`windows` crate) in `calc-com-host` |
| VBA UDF objects (private tokens, DNA IIDs) and VBA event objects (typed slots) | `calc-vba/src/runtime/spreadsheet.rs`, `calc-vba/src/events/` | the descriptor (`excel.json`, `office.json`) and one VBA projection onto `ObjectModel` (`calc-vba`, `calc-host-vba`; section 8, dc-piw0.5) |

What stays: the session's one event source with its observer fan-out (`calc-host/src/events.rs`
`WorkbookEventObserver`, 9159812c), the one EnableEvents switch, the session reference tracker for Range
identity, the session's reference binder (`HostState::resolve_reference_text`), the XLL C API
(`calc-xll-host`, not an object model).

## 2. Rules

1. **One descriptor.** Every interface fact (IID, DISPID, vtable slot, parameter list with `[lcid]` and
   `[out, retval]`, optional and default values) comes from `crates/calc-object-model/descriptor/*.json`,
   generated from the installed type libraries. No projection keeps a member table.
2. **One semantic owner per member.** A member is implemented once, in a profile, against Automation values
   and object identities. COM, VBA and JavaScript call the same implementation.
3. **Projections translate.** The COM projection lowers VARIANT/vtable/IDispatch calls to `Call` and back.
   It holds no workbook state and answers no member itself.
4. **Complete layouts or nothing.** An interface the projection advertises (answers QueryInterface for) has
   every vtable slot of the descriptor filled with a function of the right signature. Members without a
   handler answer the uniform refusal. An interface whose layout we cannot generate is not advertised
   (answer 14, 3.5).
5. **The same answer on every route.** A refusal is run-time error 1004 with the text "DNA Calc does not
   model `<Interface.Member>` yet (`<bead>`)": through the vtable `SetErrorInfo` + `0x800A03EC`; through
   `Invoke` `DISP_E_EXCEPTION` with that EXCEPINFO, or the same HRESULT when EXCEPINFO is null; and a typed
   refusal on the calling formula when the call happens inside a worksheet invocation (honesty rule 2).
   This closes 14.c (dc-1nbp.4) by construction.
6. **Excel's behaviour, measured.** Semantics follow Excel; where unmeasured (Value date/currency
   conversion is measured but not yet implemented; multi-area and mismatched-shape writes) the member
   refuses until dc-1nbp.6 (14.e) measures it. Range identity is measured (section 9).
7. **The engine does no more than Excel**, and the Formula Explorer uses only application members that need no workbook (dc-svqh).
   See [Front-end scope](../plan/FRONT_END_SCOPE.md) for the formula-only host level.

## 3. The descriptor

- `tools/com-descriptor` (Rust, Windows) reads a type library through `LoadRegTypeLib`/`ITypeLib` and writes
  the listed types to JSON. Lists: `descriptor/<library>.interfaces.txt`. Libraries: Excel 1.9 (EXCEL.EXE
  16.0.20527), Office 2.8 (MSO.DLL), Add-in Designer 1.0 (MSADDNDR.OLB). The file version is recorded.
  The exporter reads every enumeration and member from the library independently of the selected
  interface list. CalcVBA uses the generated enum types and constants when the descriptor has them.
- For a dual interface the JSON holds the vtable view: every parameter in order, `slot = oVft / 8` (x64),
  `vtable_slots` counting IUnknown and IDispatch. A dispinterface has DISPIDs only and 7 slots.
- Names and ABI facts only, no documentation strings. These are the facts any client compiled against
  Excel's type library already carries (PIAs, Excel-DNA, xlOil); we record them for interoperability, as
  `projection.cpp` already did from the same library.
- `descriptor/reach.json` is maintained separately from the generated libraries. The object model
  applies it by declaring interface, member and invoke kind. The descriptor test checks that every
  overlay key still resolves after regeneration.
- Growth: to advertise a new interface (Font, Interior, ListObject, ...), add its name and regenerate.
- Coverage: each profile can list what it implements against what the descriptor holds
  (`Handlers::implemented`), so "how much of the object model works" is a count, not a claim.

## 4. Values, objects, identity

- `AutoValue` (calc-object-model): Empty, Null, Missing, Bool, I2, I4, R4, R8, Currency, Date, Text
  (UTF-16, `ExcelText`), Error (CVErr number), Object (`ObjectRef`), Foreign (a client's own IDispatch,
  borrowed for a call unless a member explicitly takes ownership), and Array (rank and lower bounds
  preserved for Automation). Range.Value returns a 1-based matrix and chart series return 1-based vectors.
- `ObjectRef { interface, key }`: the default interface and what it denotes. Workbook objects name session
  identities and are resolved on every call. A Range is a `StoredReference` handle of the session tracker
  (harvest finding 1), released when the last wrapper is released (`ObjectModel::released`).
- The COM projection shares one Application wrapper across acquisitions on its STA. Window and
  Range acquisitions have separate identities, matching the measured Excel identities below.
  The second-apartment and no-Office measurements remain with dc-6332.16.

## 5. Dispatch and profiles

`ObjectModel` (trait): `application()`, `invoke(target, call)`, `released(target)`, `record_refusal(error)`.
`Handlers<C>`: a profile's member table keyed by descriptor identity; registration by `Interface.Member`
text panics on a name the descriptor lacks.

| Profile | Crate | Members (first set) |
|---|---|---|
| **values-only**: application members that need no workbook. the Formula Explorer uses it; DNA Calc's workbook profile falls back to it | `calc-object-model` (`profile::values_only`), portable, host services through a small `ApplicationHost` trait (Hwnd, Run, version) | Application and Book1 shell, including AutomationSecurity get; WorksheetFunction scalar/array calls through the function catalogue. Caller, ThisCell, Range, Union refuse with Excel 1004 "needs a workbook: open in DNA Calc" (dc-svqh). Inline harness event targets answer geometry only. |
| **workbook**: DNA Calc's workbook members | `calc_host::automation` (calc-host), over the session | Application/Workbooks/Workbook/Worksheet/Range metadata and reads; Worksheet.Range/Cells/Index, Workbook.Sheets/Worksheets/Names, Range.Cells/Item/Offset/Resize/Areas/EntireRow/EntireColumn, Areas and workbook Names/Name queries. WorksheetFunction uses the invocation's callback or the session's catalogue services. Range.Value/Value2 writes and ClearContents, Application/Worksheet/Range calculation use Automation ingress outside worksheet invocations. |
| **Legacy Office menus** | `calc-object-model::command_bars`, held by `HostRuntime` for workbook callers | CommandBars and their controls. VBA and COM use the same registry. `dnacalc serve` presents workbook menus on the Add-ins tab. |
| **COM by nature** | `calc-com-host` | COMAddIns, COMAddIn (connect through IDTExtensibility2), ribbon GetCustomUI |

Session access for the workbook profile (calc-host): one trait the desktop implements, with three contexts:
- **worksheet invocation** (an XLL or VBA UDF is running): reads go through that invocation's
  `UserFunctionContext` (`values_of`, `caller`, `retain_reference`, `resolve_reference`), so dependency
  and read rules stay the evaluator's;
- **event** (inside `WorkbookEventObserver::worksheet_change`/`after_calculate`): the borrowed
  `&mut HostSession` (so `Target.Value` works in a SheetChange handler);
- **command** (an add-in command, a ribbon callback, a client call outside calculation): the session,
  borrowed for the call; busy is a typed refusal, never a deadlock.
Writes (Range.Value2 put, Calculate) go through the session's Automation ingress in the event and command
contexts only, as the VBA event route already does; inside a worksheet invocation they are Excel's 1004.
The command host implements `AutomationHost::with_session_mut` (its default is a typed refusal for read-only
hosts). Both the desktop host (`apps/dna-calc-desktop/src/automation.rs`, since dc-km7i) and event loans supply
mutable session access over the same Automation ingress.
The hooks must also say which kind of invocation is running (XLL or VBA), because ThisCell differs.

Address formatting, Union geometry, Rows/Columns/Count are one portable module (`calc-object-model`), so the
CalcVBA session can drop its own copies later.

## 6. The COM projection (Rust, `calc-com-host`)

- **Wrapper**: `#[repr(C)]` object with a vtable pointer, an atomic reference count, the `ObjectRef` and a
  weak link to the projection. Release of the last reference calls `ObjectModel::released`.
- **Dispatch-only types**: Excel's library makes Range, Window, Windows, Areas, Names, Name,
  WorksheetFunction and the event interfaces dispinterfaces (7 slots); their vtable twins (IRange 260
  slots, IWindow, ... IAppEvents) are separate hidden types, not in the descriptor. The projection answers
  those objects as Excel's library declares them: IDispatch only. A twin is added to the descriptor and
  advertised only when a client is shown to ask for it.
- **QueryInterface**: IUnknown; IDispatch; the default interface's IID and the IIDs the descriptor gives the
  object (a coclass's interfaces, a base chain such as CommandBarPopup → CommandBarControl);
  ISupportErrorInfo; IConnectionPointContainer for objects with a source interface (Application: AppEvents).
- **Vtables, generated**: `build.rs` reads the descriptor JSON and, for each advertised interface, emits a
  static vtable whose entry `n` is a thunk monomorphized for (interface, slot `n`). On x64 the thunk's
  signature gives each parameter its register class from the descriptor (R4 as f32, R8 and DATE as f64,
  everything else one 64-bit integer slot: pointers, BSTR, I4, BOOL, VARIANT by address).
  The thunk collects the raw arguments and calls one decoder, which reads the slot's member from the
  descriptor, converts each argument by its declared type to `AutoValue`, calls `ObjectModel::invoke`,
  writes the `[out, retval]`, and maps errors by rule 5. Only x64 is built (`compile_error!` elsewhere).
- **IDispatch**: `GetIDsOfNames` from the descriptor (case-insensitive, parameter names for named
  arguments); `Invoke` decodes DISPPARAMS (reverse order, named arguments, DISPID_PROPERTYPUT, VT_BYREF,
  omitted optionals) into the same `Call`. `GetTypeInfo` serves type information built once from the
  descriptor with `CreateTypeLib2` (names and FUNCDESCs, so `TypeName` and late-bound introspection work).
- **Events**: connection points per source interface; `EventSource::raise` invokes subscribers with the
  descriptor's DISPIDs, snapshotting subscribers so a handler can Unadvise during delivery.
  The Application also accepts an `IID_IDispatch` connection point for late-bound AppEvents clients.
- **Activation**: WM_GETOBJECT with OBJID_NATIVEOM returns the Window object (`LresultFromObject`), as
  Excel-DNA's and xlOil's `AccessibleObjectFromWindow` expect. The full Windows desktop can also
  publish its Application and file-backed workbook in the ROT and expose a local class factory for
  `DnaCalc.Application`. The server class uses a DNA Calc CLSID.
- **Threading**: the projection lives on the workbook window's STA. Direct calls through a raw
  interface pointer on another thread return `RPC_E_WRONG_THREAD`. A COM-marshaled call goes
  through the apartment proxy. Its admission while the owning STA calculates is measured
  independently of the raw-pointer check.
- **Foreign interfaces we call** (IDTExtensibility2, IRibbonExtensibility, IRtdServer) are declared with
  the `windows` crate's `#[interface]` and checked against the descriptor by a test (IID, slot order,
  and generated exact native function-pointer types for every parameter). Version/Hwnd layout
  verification callers are generated from the descriptor too.
  The RTD update sink (IRTDUpdateEvent) is free-threaded and implemented with `#[implement]`.
- **Rust API** kept for callers (`calc-addin-host`, the two desktop apps): `Projection::new(hwnd, host)`
  with the profile (`ObjectModel`) supplied by the application, `get_object`, `verify_layout`,
  `close_addins`, `ribbons`, `run_early`, event raising; `RtdClient` unchanged.

## 7. The C++ goes

`projection.cpp`, `projection-office.h`, `rtd.cpp`, `rtd-interfaces.h`, `value.h` and the `cc` build are
deleted when the Rust projection passes the same tests: each `dna_com_test_*` and `dna_rtd_test_*` becomes a
Rust test driving the real vtables and IDispatch (Windows), plus the page acceptance of sol3's runbook
(`calcvba-udf` 20/20, X19 metadata and values, Excel-DNA and xlOil AppEvents).

## 8. Later routes

- **VBA (CalcVBA)**: our object model is an ordinary library for VBA, with objects that stay Rust objects in
  the process (dc-dls0z). `calc-vba` gives CalcVBA the descriptor's type information for the "Excel" and
  "Office" references (Excel's and Office's real IIDs, DISPIDs and vtable slots), and every object it hands
  over is a CalcVBA `HostObject` with services of its own: members early and late, enumeration, events, type
  name and default value. CalcVBA asks the object, on VM3 and on the JIT, by the same route whether the
  source binds it early or late. The members of the model's objects go to the same `ObjectModel` profiles as
  every other caller's (`WorkbookAutomation` in DNA Calc; invocation or `ValuesOnly` in the Formula
  Explorer). Forms, controls, pages and MSForms' own return values are objects of the same kind. The host
  (`runtime/spreadsheet.rs`) is asked only about outside objects (section 8a) and for the value of the
  one-slot Range that a compiled worksheet function takes (`typed_range`).
  Two things are not like an ordinary library: a document module (`ThisWorkbook`, `Sheet1`) is a class of the
  VBA project and one of our objects at once, and a UserForm is a class of the VBA project with a designer
  behind it. `WithEvents` on Application, Workbook and Worksheet objects uses the object's event service;
  Application events that DNA Calc does not raise yet are refused by name (dc-p89s2).
  Handlers run in Excel's order (Excel 16.0.20625, dc-2b973). For an event of Excel's own objects the variables
  come first, the one set last before the others, and then the sheet's or workbook's own module. For an event
  that a class of the project raises, the variable set first comes first. A form's own handler for a control
  comes before the variables', which run in the order they were first set. A handler that waits for a dialog goes on as itself, and the ones after it follow,
  whichever variables were set or cleared meanwhile.
  **Identity.** Each read makes a new wrapper, and no table of them is kept. `Is` asks the library whether two
  wrappers are one object (`HostObjectServices::is_same_object`), so a member call does nothing extra. One object
  each: the Application, a workbook, a sheet, a chart sheet, a chart, a name, a drawn shape, a sheet's `Shapes`, a
  table and a table's column. Made anew at each read: a range, a font, a window, a chart frame and its shape, a
  series, an axis, a comment, a style, a table's row, `PageSetup` and the other collections
  (`ObjectKey::is_one_object`; dc-23dqm). A `Dictionary` key is compared the same way.
- **JavaScript**: Office.js-shaped batches over the same `ObjectModel`, once J1-J5 measure Office.js
  (deferred; harvest 14 section 6).

## 8a. Objects outside DNA Calc: the contract with CalcVBA (dc-b07i8)

DNA Calc's own library ("Excel" and "Office" references, `Application` and everything reached from it, the
UserForm and MSForms objects) is one COM library among the libraries a VBA project can use. DNA Calc answers
for the objects of its own library and for nothing else. Every other object is an **outside object**, and
every request about one goes to CalcVBA unchanged, whether the source binds it early or late, whether or not
the project has a reference to its library, on VM3 and on the JIT. DNA Calc adds no rule of its own in
between. Our own library's objects answer for themselves (section 8).

| Request | Who answers | What VBA sees when it fails |
|---|---|---|
| **Create**: `New`, `As New`, `CreateObject`, a library's application object | CalcVBA: a portable class it offers, otherwise the registered COM class | 429 |
| **Get**: `GetObject(, class)`, `GetObject(path)` | CalcVBA: the running instance, or the object the path names. `GetObject("", class)` creates | 429 for a class, 432 for a path |
| **Call**: a method or property, early or late | CalcVBA: the vtable slot, or `IDispatch` when the member has no usable slot | The server's own number, description, source and help; 438 for a member the object does not have, 430 for an interface it does not have |
| **Enumerate**: `For Each` | CalcVBA, one item at a time | 438 for an object without an enumerator, otherwise the server's error |
| **Events**: `WithEvents` | CalcVBA, on the VBA thread | 459 |
| **Release**: `Set x = Nothing`, end of scope, project reset or close | CalcVBA holds the reference and releases it on the VBA thread. DNA Calc keeps none | Nothing |

These are ordinary VBA errors: `On Error` catches them and `Err` holds them. A member of our own library
that is not built yet is a different thing and keeps its typed refusal (rule 5).

| Platform | Outside objects |
|---|---|
| Windows | The registered COM classes and running objects of the machine, as in Excel |
| Linux, macOS | No system COM. The portable classes CalcVBA offers; any other class is 429, a path 432 |
| wasm (browser) | As Linux, limited to the portable classes that need no file, process or network access the page lacks |

**Levels.** Unguarded behaves as VBA does with macros enabled. Guarded is the only level that says no, and
what it says is an ordinary VBA error. Today Guarded (`PolicyMode::Safe`):
- refuses to create or get an outside object, with 429; `GetObject` with a path also needs `fs.read`;
- checks every call, enumeration and event subscription on an outside object the code already holds, with
  the same 429;
- refuses to compile against a type library other than VBA, Excel, OLE Automation, Office and Scripting
  Runtime;
- does not check release, or anything about our own library's objects.

[CODE_EXECUTION_POLICY.md](CODE_EXECUTION_POLICY.md) sections 2 and 3 describe a different Guarded (one
check, when the object is obtained; a reference is not an activation). That is dc-i1l9w and is not built.

**The record.** Every request above leaves one typed record (`calcvba_hal::outside::OutsideCall`) in the
load's audit log: class, member, early or late, route, who decided, the server's HRESULT and text, the VBA
error, module and line. The last failure is always kept (`AuditHandle::last_failure`); the rest only after
`record_calls`, and argument values and `GetObject` paths only when asked for. VM3 and the JIT leave the same
record. A project that makes outside objects runs on the general route, not on the typed worksheet-function
route.

**DNA Calc's own refusals.** What DNA Calc still refuses itself on this route is one typed list,
`OutsideRule` (`crates/calc-vba/src/runtime/outside_rules.rs`), and the table generated from it is
[vba-outside-rules.md](../generated/vba-outside-rules.md) (dc-w80or). Nearly all are "this platform has no system
COM", with the error Excel gives for a class that is not there.

**Where the code still differs.**
- The Windows route is type-checked on Linux and has not run on Windows yet (dc-jhrky, dc-3rj1l).
- `WithEvents` on an outside object is not wired on the JIT (dc-o1mu7).
- The browser has no portable class beyond `Scripting.Dictionary` and `VBScript.RegExp` (dc-loed5).

## 9. Measured Excel behaviour these members follow (dc-1nbp.6, 2026-11-14)

From `crates/calc-xll-reference/traces/2026-11-14-om-probes/` (Excel 16.0.20527.20150, three fresh runs,
identical):
- **Range has no vtable**: a live Range refuses QueryInterface for IRange; every Range call is
  `IDispatch::Invoke`, including from early-bound PIA clients. Same for Areas. Only interfaces such as
  `_Application` are called through their vtables.
- **Identity**: two acquisitions of `Range("A2")` are not `Is` (different IUnknowns). One wrapper per
  acquisition is right.
- **Held Range**: follows an inserted row (`$A$3`, value 20); after its row or sheet is deleted every
  access raises 424 (`0x800A01A8`).
- **Value vs Value2**: Value of a date-formatted number is VT_DATE (same bits), Value2 VT_R8; a time-only
  format gives R8 for both. Value is VT_CY (4 decimals) where the first section of the format holds the
  Windows region's currency symbol, bare or alone in quotes, as the Currency style does; another symbol, one in
  brackets (`[$R-1C09]` in South Africa too) or one after a backslash gives R8. A VT_CY put into Value is stored to
  the cent and gives a General or a text cell the region's format 7; Value2 stores it whole (dc-xepkm, 196 cases
  under en-ZA and en-US). Out-of-range CY/date: DISP_E_EXCEPTION scode `0x8002000A`.
  Empty VT_EMPTY, `""` zero-length BSTR, `#N/A` VT_ERROR `0x800A07FA`, a block a 1-based 2-D array.
- **Errors**: `Application.Range("not a range")`: DISP_E_EXCEPTION with scode `0x800A03EC` and no
  description (vtable: `0x800A03EC`, no IErrorInfo). Union across sheets: 1004 "Union method of
  Application class failed" (`0x800A03EC` with a null EXCEPINFO).
- **Union**: areas keep argument order; Count counts overlaps (Union(B2:C3,F5,C3:D4).Count = 9);
  Rows.Count, Row and Column come from the first area; For Each visits overlapping cells twice.
- **Multi-area Value2 put**: a conforming 2×2 array repeats in both areas of `B2:C3,F5:G6`.
  A 1×1 array fills every selected cell. DNA Calc applies both through one Automation edit.
- **Address**: each area formatted alike; External gives `[Book]Sheet!` once; R1C1 relative without
  RelativeTo is relative to A1.
- **Optional arguments**: Empty for RowAbsolute is False; Null and Error mean "use the default";
  `Range("A1", Empty/Null/Error)` is 1004; `Value(Null)` is a type mismatch (`0x80020005`).

The two X19 `COM_IDENTITY` and `COM_STA2` trials recorded in dc-6332.16 used Excel 16.0.20527.
`Application.Application`, `Application.Parent`, `Window.Application` and
`Window.Parent.Application` all returned the same controlling IUnknown as the initial Application.
Two `AccessibleObjectFromWindow` acquisitions and two Range acquisitions each returned distinct
IUnknowns. Across the second STA, marshal, unmarshal and QueryInterface for Application all
succeeded. The proxy's Version call returned `RPC_E_CALL_REJECTED` (`0x80010001`) while Excel
calculated.

The DNA Calc acceptance for dc-6332.16 needs both Application acquisition and marshaled calls
on the full workbook host, including an idle call and a call during calculation. The existing
`GetTypeInfo` test covers a projection-supplied Range type. Running on a Windows machine without
Office establishes whether the corresponding Application interface can also be marshaled there.

## 10. Coverage

Measured on Linux by `cargo xtask check --base ab9b9397`
(2026-11-14; the report-object rows and totals re-measured after the descriptor regeneration, dc-piw0): `values_only_descriptor_coverage_lists_every_registered_member` and
`workbook_descriptor_coverage_lists_own_and_inherited_members` print every registered member and the
counts below. A member is a descriptor `(interface, DISPID, invocation kind)`, so get and put count
separately. Workbook counts include the values-only fallback, with overrides counted once.

These are **registered handler counts**, including conditional refusals and the values-only workbook
refusals. They do not claim every argument form works. All 420 WorksheetFunction members share a handler;
402 of its 417 method names resolve in the catalogue. The other methods refuse naming the member.
Catalogue availability does not establish that a particular function or argument set is implemented.

| Interface | Descriptor members | values-only handlers | Workbook handlers |
|---|---:|---:|---:|
| _Application | 467 | 18 | 21 |
| Workbooks | 19 | 5 | 5 |
| _Workbook | 282 | 6 | 9 |
| _Worksheet | 151 | 3 | 10 |
| Sheets | 22 | 0 | 5 |
| Range | 253 | 9 | 23 |
| Areas | 7 | 0 | 5 |
| Names | 8 | 0 | 5 |
| Name | 36 | 0 | 5 |
| Window | 107 | 3 | 3 |
| WorksheetFunction | 420 | 420 | 420 |
| ListObjects / ListObject / ListColumns / ListColumn / ListRows | 9 / 59 / 8 / 16 / 9 | 0 | 4 / 11 / 3 / 2 / 2 |
| ChartObjects / ChartObject / _Chart / ChartTitle | 54 / 49 / 208 / 48 | 0 | 4 / 11 / 9 / 2 |
| SeriesCollection / Series | 11 / 113 | 0 | 3 / 3 |
| Shapes / Shape / TextFrame2 / TextRange2 | 29 / 109 / 35 / 44 | 0 | 8 / 23 / 1 / 2 |
| FillFormat / LineFormat / ColorFormat / ConnectorFormat | 48 / 33 / 14 / 15 | 0 | 1 / 3 / 2 / 8 |
| All complete advertised layouts | 3,545 | 464 | 613 |

The total also includes descriptor interfaces with zero handlers in these two profiles: Windows,
AppEvents, WorkbookEvents, DocEvents, IRtdServer, IRTDUpdateEvent, IAccessible and the Office/Add-in
Designer interfaces. Office/RTD semantics belong to the COM composition and are outside these profile
counts. Complete-layout selection follows the descriptor's slots, as the Rust projection generator does.

Tests use a real opened workbook, the evaluator's actual UDF context, session dispatch and the existing
event observer. They check nested event writes, one Change per transaction, scalar/array types, atomic
shape refusal, held collection/range/name identities, and worksheet-invocation 1004s. WorksheetFunction
Match's 1004 description is explicitly **unmeasured E7 text**, as directed by the owner.

## 10a. Report objects (dc-piw0, lanes eng1 and eng2, 2026-11-14)

Tables, charts and drawings a macro builds are workbook-profile members in
`calc_host::automation::report` and `report_draw`: 102 members (ListObjects, ListObject, ListColumns,
ListColumn, ListRows, ChartObjects, ChartObject, Chart, ChartTitle, SeriesCollection, Series, Shapes,
Shape, TextFrame2, TextRange2, FillFormat, LineFormat, ColorFormat, ConnectorFormat), each one handler
over the session's commands (`WorkbookCommand::Table`, `ChartCreateEmpty`, `ChartSource`,
`ChartFrame`, `ChartProperties`, `Shape`), in the command and event contexts only. Objects are
`ObjectKey::Report { workbook, sheet, item }`. They register only where the descriptor holds the type;
the Windows regeneration of 2026-11-14 holds all of them (`report members: 102 registered, 0 pending`,
test `report_members_register_where_the_descriptor_describes_them`).

Defaults and errors are Excel's recorded ones (`~/codex-runs/eng1/excel-answers.md`, Q0 to Q8, an
owned Excel session on the Windows machine), pinned by the tests `dc_piw0__excel_answers_*` in
`crates/calc-host/tests/automation.rs`: names (`Rectangle 2`, `Straight Connector 5` for a line,
`Straight Arrow Connector 6` for a connector, `Chart 1`), shape identities from 2 in one counter
shared by charts and shapes, `Shape.Type` and `AutoShapeType`, connection sites, two-cell anchors with
no `editAs`, the text box's and the connector's default style, error numbers and descriptions.
`ChartObjects.Add` makes an empty chart at once (saved as a column chart with a legend and no
series); `SetSourceData` replaces the series and reads the range as Excel does (series along the
shorter side of the data, rows when equal, a table's range by columns, text first row and first
column as names and categories). Drawing objects the file holds are never rewritten; changing one
refuses naming dc-zjsg.4.

Axes (dc-oxh8w.11): `Chart.Axes(xlCategory|xlValue)` and `Axis.MinimumScale`, `MaximumScale`, `MajorUnit`, their `...IsAuto`,
`ReversePlotOrder` and `Type`, over `WorkbookCommand::ChartAxis` (`chart_axes.rs`). Reading an automatic scale returns the renderer's scale (`chart::axis_scale`), and `...IsAuto = False` from automatic freezes it
(dc-oxh8w.13). Chart.Export is dc-oxh8w.22; chart sheets, secondary axis groups and the Axes collection are dc-oxh8w.23.
Axis titles and tick-label formats (dc-oxh8w.12): `Axis.HasTitle`, `AxisTitle.Text/Caption` and `TickLabels.NumberFormat/NumberFormatLinked` over
`WorkbookCommand::ChartAxisLabels`; the writer saves `c:title` and `c:numFmt` (retained and newly made charts). Formats beyond the six the
loader reads, plot/chart-area formatting, `Format.Fill` and `Border` are dc-oxh8w.31.
Series colour (dc-oxh8w.19): `Series.Interior` and `Interior.Color` (BGR number) over `WorkbookCommand::ChartSeriesStyle`; the Range.Interior handler (dc-oxh8w.2) must take over `ReportItem::SeriesInterior`.
Data labels (dc-oxh8w.18): `Series.HasDataLabels`, `Series.ApplyDataLabels` and `Series.DataLabels` with `DataLabels.ShowValue/ShowCategoryName/
ShowSeriesName/ShowPercentage/Position/Separator` over `WorkbookCommand::ChartSeriesLabels`; the writer saves `c:dLbls` (rewritten in place on a
retained series, new on a made one). The DataLabels members register once the descriptor holds the type (Windows regeneration); labels of single
points, Position defaults and label text formatting are dc-oxh8w.29.

What is not Excel's yet: a table name that is not a defined-name shape (`1bad name`, `R1C1`) is
refused where Excel accepts it; `ListObjects.Add` with xlNo, or without xlYes over a first row that
is not text, refuses where Excel inserts a header row; `ListObject.Range = ...` is refused (Excel
deletes the table); shape identities are not kept when the newest object is deleted (Excel never
reuses them); the default column width and row height follow the workbook's own font, so a Calibri
workbook anchors differently from the Aptos Narrow one Excel recorded (72 pixel columns, 14.25 pt
rows); `a:rPr lang` is `en-US` where the recorded machine wrote `en-ZA`.

## 10b. Who owns an object (dc-3zb90)

`calc_host::automation::ownership` answers `Application`, `Creator` and `Parent` for every Excel and Office class that has
a member of its own in the workbook profile and had none of these. It registers last, so a class that a later change
starts to model gets them without a line of its own; a new kind of object needs its place in `report_parent` or
`owned_parent`, and refuses until it has one.

Excel 16.0 build 20625 answered for 317 objects on 25 Dec 2026 (dc-3zb90). `Creator` is always 1480803660 and `Application`
always Excel's. `Parent` has no single rule: most members of a collection belong to the collection's owner, but `SortField`,
`TableStyle`, `IconSet`, `Error` and `CustomXMLPart` belong to the collection, a `Series` to its `ChartGroup`, a `DataLabel`
to its `Point`, and a cell's `Hyperlinks` to the worksheet. So ask Excel for each new kind of object. Two differences are
known: Excel gives the object that something was reached from, so a conditional format rule asked from one cell gives that
cell (here, the cells the rule applies to), and the font of `Characters` or `DisplayFormat` gives that object (here, the
range).

`Shape.ConnectorFormat` is Excel's own interface since 25 Dec 2026 ({0002443E-0000-0000-C000-000000000046}, `BeginConnect`
1750). Before that the descriptor had only Office's of the same name, which has other DISPIDs.

## 10c. Custom XML parts (dc-3zb90)

`calc_host::automation::custom_xml` answers `Workbook.CustomXMLParts`: the parts, their nodes and their prefixes. A part is
known by its ID (`itemProps`), a node by its number in the part's `calc_xml::XmlTree`. A change is written at once to
`HostState::custom_xml_parts`, marks the workbook unsaved and is not undone by Undo; the save writes only the parts that
differ (`calc_doc::save::custom_xml_parts`). DNA Calc's own items (`urn:dnacalc:`) are not listed. Refused: schemas and
validation (`SchemaCollection`, `Errors`), `Load` from a file, changing the three built-in parts, and the
events. Compared with Excel's 54 answers of
25 Dec 2026; a part that is added without XML and never loaded is not saved, which is a guess.

## 10d. Charts formatted by macros (dc-3zb90)

A `ChartGroup` is one plot of the chart. A macro holds a `Series` by the series' own number (`c:idx`), so that it is still
the same one after `AxisGroup` or `ChartType` has moved it to another plot; a chart whose file gives two series one number
is addressed by place. Points, trendlines, error bars and labels hold their series the same way.

Changes to marks go through `WorkbookAutomation::change_chart`: the handler changes a copy of the chart, and
`prepare_changed_chart` refuses what the saver cannot write. So a property that a new chart takes can still be refused for a
chart of the opened file, with the saver's reason. `save/chart/looks.rs` writes the gap, overlap, colors by point, first
slice, doughnut hole, markers, smoothing, the color below zero, slices pulled out and plain fills of points.
`Format.Line` and `Border` are one outline.

Not there: equations and R-squared of trendlines, their formats, custom error bars, the line of one point, fills that are not
one plain color, chart fills switched off, `Series.Formula` with another plot order.

Excel answered 67 questions about these members on 25 December; its answers are the fixture `chart_answers.txt` of
calc-host-vba's ordinary macros. A series has its place in the chart by `c:order`, not by its place in the file
(`Chart::series_order`). `ChartType` of a chart whose series have different types is -4111.

## 10e. Members that recorded macros use (dc-3zb90)

- A picture gets its own size from its file where `AddPicture` is given -1. `Pictures.Insert` and `AddPicture` with a link
  give a linked picture (type 11, `a:blip r:link`); DNA Calc keeps the image in the file beside the link in every case.
- A macro that activates, adds, opens or closes a workbook raises `Deactivate` of the one and `Activate` of the other.
- `Range.CopyFromRecordset` reads the recordset through the host's COM (`calc-vba/src/recordset.rs`: `EOF`, then
  `GetRows`) and gives calc-host an array of fields by records, so calc-host never sees a foreign object. An Excel-DNA
  add-in that passes a recordset over DNA Calc's own COM server is refused.
- An object given to a property without `Set` (`s.Values = Range("B2:B6")`, `d("a") = Range("B2")`) reaches the member as the
  object, as in Excel. CalcVBA passes it on; `calc-vba/src/projection.rs` reads its default member unless the member
  takes objects (`takes_object`: `Series.Values`, `Series.XValues`, `IconSetCondition.IconSet`).

Excel answered 48 questions about these members on 25 December (MemberQuestions.bas); 38 of the answers are the fixture
`member_answers.txt`. Still different: `Series.PlotOrder` cannot be set, a new series has one point where Excel has none, a
label does not grow with its text, a file that is no picture is refused where Excel shows a placeholder, and
`CopyFromRecordset` of an array gives error 13 where Excel gives 424.

A VBA project hears these events of the application (dc-p89s2): making, opening, activating, deactivating, saving, printing
and closing a workbook, adding, activating and deactivating a sheet, selecting, changing, double-clicking and
calculating. Another one is refused by name (`APPLICATION_EVENTS` in calc-vba's `projection.rs`). A handler can cancel
closing, saving, printing and a double-click. In the app, a macro add-in hears of a workbook that a person makes or opens,
but not yet of a person moving from one workbook's page to another. Excel's order: when a workbook is added, opened or closed,
`NewWorkbook`, `WorkbookOpen` or `WorkbookBeforeClose` comes first, then `WindowDeactivate`, `WorkbookDeactivate`,
`WorkbookActivate` and `WindowActivate`. In the Windows app a COM add-in hears all of these of a workbook that a macro makes, before
the call returns (`HostRuntime::on_workbook_made`), and `NewWorkbook` or `WorkbookOpen` with `WorkbookActivate` of one that a person
makes or opens.

## 10f. PDF files, custom lists and other members of add-ins (dc-3zb90)

- `ExportAsFixedFormat` of a sheet, a range or a workbook writes a PDF beside the macro's other files
  (`automation/print_files.rs`). calc-host names the sheets and the application draws them: `calc-page-export` lays out the
  pages as printing does and is installed by `dnacalc` and the desktop app, which bring the fonts of the computer. In a
  browser the member is refused, as is XPS. The active sheet brings the sheets selected with it. Formulas that still show
  their file's saved values have to be calculated first, as for printing.
- `PrintOut` and `PrintPreview` of a workbook, a window or selected sheets print the sheets that have something on them as one
  job, in the order of their tabs, with page numbers that count on (`Service::PrintSheets`). From and To are places in the
  whole job, and several copies follow one after another, whatever Collate says. Of a range, several
  copies or only some pages are refused (dc-eqdas).
- `FollowHyperlink` and `Hyperlink.Follow` with a web or mail address show the person the whole address, and the page opens
  it when they agree (`Alert.opens`). The macro goes on either way. Other files than workbooks are refused.
- `Application.Visible` keeps its value and the window stays. `COMAddIns` is empty where the program hosts no COM add-ins.
- Custom lists that a program adds belong to the application until it ends. `AutoFill` and sorting use them. The lists of the
  page's own dialog are another store, so neither shows the other's.
- `AutoRecover`, `ErrorCheckingOptions` and `RTD.ThrottleInterval` keep what they are given and do nothing with it.
- `Window.ActivePane` is the pane that scrolls. The frozen panes are counted, but none of them can be had as an object.

Excel 16.0.20729 answered on 25 December 2026: `.pdf` is added to every other extension, an empty sheet is a file, a
`BeforePrint` handler that cancels stops an export with error 1004, and a custom list that exists is not added again and is no
error. A guess is left: `PageBreak` of cells that are no whole columns is the break above them. Excel's answer to the
question about it was error 1004 for the first read, `Rows(5).PageBreak` or `Range("B5").PageBreak`, and says no more.

## 10g. Plot order, add-in lists and the order of events (dc-3zb90, dc-m990x, dc-p89s2)

Excel 16.0.20729 answered 46 questions on 25 December 2026; its answers are the fixtures `plot_orders.txt`, `addins.txt`
(`ai_*`) and `application_events.txt`.

- `Series.PlotOrder` counts the visible series of its own chart group and refuses a number outside it. The number in
  `Series.Formula` counts the series of every group; one past the last is the last. A series takes its colour along,
  because `c:idx` stays and only `c:order` changes. It is refused in a chart from a file that has filtered series.
- `AddIns` holds what the Add-ins window lists and what `AddIns.Add` added until the program ends; `AddIns2` holds the open
  add-in workbooks too. An add-in is found by its title or its number, not by its file's name. `Installed` opens and closes
  an add-in workbook that a macro added; for the ones of the Add-ins window it is refused.
- `Worksheet.Calculate` raises no event and `Range.Calculate` only `AfterCalculate`. Excel was asked in automatic
  calculation with nothing left to calculate, so in the other modes our events are as before.
- Deleting the active sheet raises the events of leaving it first, and `Sheets.Add` with a count puts each new sheet in
  front. A save that a handler cancels raises no error.
- A deleted legend entry keeps its number when the series move.

## 10h. Titles, axes and legends (dc-3zb90)

A part of a chart is held by `ReportItem::ChartElement`: the part, and its side (itself, fill, line or letters). Its
`Font`, `Characters`, `Interior`, `Border` and `Format` answer in one place, `chart_element_member` in
`automation/chart_elements.rs`, before the handlers, because their classes serve cells and shapes too. The members of an
axis are in `automation/axis_details.rs`.

- Reads answer what is drawn (`ChartView`): a color of the theme is its RGB. A write changes the chart's model; the package
  writer (`save/chart/details.rs`) writes the elements that changed and leaves the rest of the part as it was.
- `Crosses` and `CrossesAt` of one axis say where the other one crosses it. The file has them at the other axis, as it has
  `AxisBetweenCategories`.
- An axis of the second group has the number of its kind and ten more. `For Each` over `Chart.Axes` goes through the first
  group and then the second, in each the value axis before the category axis.
- `ChartTitle.Text = "=Sheet1!R1C1"`, which Excel's recorder writes, links the title to the cell, as `Formula` does. A text
  that names no cell leaves an empty title, whose `Formula` is `=`.
- `ChartArea.Font` is the font of every text of the chart: a put replaces what the parts said themselves. The
  title gets a fifth more than its size, and loses a size of its own also when only another property is put.
- Taking a title or a legend away forgets its looks. A deleted legend entry stays deleted until then.
- `ChartType` can be put before the chart has any cells, for every kind.
- `Select` of a part selects its chart, and `Selection` answers the part.
- `Chart.DisplayBlanksAs`, the data table and `ApplyDataLabels` for every series are in `automation/chart_more.rs`. A chart
  sheet is deleted, moved and counted as the sheet it is; an embedded chart gives an error for those.
- An axis title shows a cell as the chart title does: `ChartAxis::title_formula` keeps the reference, the view and the
  macros answer the cell's present text, and the file gets both. A new text in an opened file replaces the letters only.
- Refused: the looks of some letters of a title only, titles and legends moved by hand
  (`Left`, `Top`, `Width`, `Height`), the font of one legend entry, `LegendKey`, `xlVertical`, shadows, pictures and
  gradients behind texts, and `CategoryType` that would make the other kind of axis.

Excel 16.0.20729 answered 57 questions about these and about section 10f on 25 December 2026 (`TitleAxisQuestions.bas`,
fixture `title_answers.txt`; `chart_elements.txt` has our own cases, also in a workbook that was saved and opened again):

- What nothing states is automatic: fills and outlines of titles and legends answer -4105, their color -2, their line width
  a number that is no width, and `Visible` msoTrue. Axes and gridlines answer -4105 as well, with their gray and 1 point.
- A title that a macro makes is bold. `Font.Bold` says so, and `Format.TextFrame2.TextRange.Font.Bold` does not.
- What an axis or a legend does not have is error -2147467259, "Method 'X' of object 'Y' failed". `BaseUnit` of a category
  axis without dates is no error.
- The value axis is the first in names (`Axis 1`, `Text Axis 1`, `Gridline 1`), the category axis the second.

Known to differ: a part of a title can have its own looks, and the rest is then no
longer bold by itself. `HasDisplayUnitLabel` stays off for the next unit after it was switched off and the unit removed.
`CrossesAt` of a category axis is 0 until something is put, and 1 when it is automatic again; here it is 0 for both. To ask
again: an axis with a logarithmic scale (the question asked for `LogBase` of a linear one first, which is an error), names of
gridlines beside `Gridline 1` and `Gridline 4`, and names of secondary axes.

## 10i. Workbook and sheet settings, links and Excel 4 macros (dc-3zb90)

- Settings of the file that nothing on the screen changes are kept in one place, `calc_doc::BookSettings`: attributes of
  `workbookPr`, `readOnlyRecommended`, the sheets' custom properties and the links a macro broke. The host holds what
  macros changed and the save writes only that. They are not undone. A new one of this kind is an entry there and a handler
  in `automation/book_settings.rs`.
- `Worksheet.CustomProperties` are read from and written to the sheet's `customProperty` parts as UTF-16 text. They go
  along when a sheet is copied.
- `Workbook.BreakLink` puts values in place of the formulas that use the link. The save drops the link's part and numbers
  the others again, in formulas and names. A binary workbook keeps the part.
- `FollowHyperlink` and `Hyperlink.Follow` go to places in a workbook and open workbook files as `Workbooks.Open` does. A web
  address or another program's file is refused (dc-7e5b6).
- `ExecuteExcel4Macro` (`automation/excel4.rs`) serves what macros use it for: the information functions, the commands that
  add-ins can call, formulas in R1C1 form, the ribbon through `SHOW.TOOLBAR`, and a cell of a closed workbook, which is
  opened for the question with events off and closed again.

Not there: `DisplayRightToLeft` (the display is not mirrored), `UpdateLink`, `LinkInfo`, `SetBackgroundPicture`,
`FindFormat` and `ReplaceFormat`.

Excel has not answered questions about this section yet. To ask: two custom properties with one name, what kinds of value
they keep and their `Parent`; whether Excel reads our parts; the errors of `BreakLink` and `ExecuteExcel4Macro`.

## 10j. Copied sheets and drawing objects (dc-3zb90)

- A sheet is copied (`sheet_copy.rs`, by macros and by the page) with its shapes, pictures, form controls, tables, sparklines
  and links to places. A copied table has the name of its table and the number it gets (`Table1` gives `Table12`), and the
  copy's formulas name the copy's tables. Texts that shapes take from a cell of the sheet read the copy.
- A shape the file stores is written from its element there, whatever sheet its copy is on: `Shape::copy_from` names the
  drawing part. Pictures and links get relationships of the new drawing; other parts are refused.
- `Copy`, `Cut` and `Duplicate` of shapes, pictures and charts, and `Worksheet.Paste` of them, are in
  `automation/object_clipboard.rs`. What was copied is `ObjectCopy`, as for the page. A pasted object is selected.
- `ShapeRange.Align` and `Distribute` move the shapes among themselves; Excel has no other way.

Refused: sheets with PivotTables, scenarios, slicers, SmartArt, equations, ink, OLE and ActiveX objects, tables that a query
fills, objects pasted into another workbook, copied form controls outside a sheet copy, and `CopyPicture`. The letters of a
copied button are Excel's default ones: the model does not hold their font.

To ask Excel: the names of copied tables and shapes (here a pasted object whose name is taken gets a number), where `Paste`
puts an object without a destination, and how far `Duplicate` moves a chart.

## 10k. Sparklines, text files and shapes that show a cell (dc-3zb90)

- `Range.SparklineGroups` and what is in it (`automation/sparkline_groups.rs`) make the changes of the Sparkline tab
  (`crate::SparklineChange`). A group is held by a cell of one of its sparklines, so it is the same object while others come
  and go. After `ModifyLocation` or `Modify` it is found through its new cells only.
- `Worksheet.QueryTables` and `Workbook.Connections` (`automation/query_tables.rs`) are what the file holds of connections and
  query tables (`calc_doc::Queries`): a setting is the attribute of the same meaning. The settings of a query over a
  database or a web page can be read; `Add` and `Refresh` take text files only (`TEXT;path`).
- `QueryTable.Refresh` reads the file by the rules of `Workbooks.OpenText`, in US English, with the query's own separators
  and fixed widths, waits for it also with `BackgroundQuery:=True`, and moves the cells beside or below as `RefreshStyle`
  says. The cells filled are those of the sheet's defined name with the query's name. `TextFileTrailingMinusNumbers`,
  `TextFileVisualLayout`, `CommandType` and `RefreshWithRefreshAll` have no place in the file and are forgotten with it.
  `Workbook.RefreshAll` refreshes them one after another and then the PivotTables, when all connections are to text files.
- `BeforeRefresh` and `AfterRefresh` reach a `WithEvents` variable of the workbook's own project and an add-in's listener
  (`RefreshEvents`), for `QueryTable.Refresh` and `RefreshAll`, not for
  `WorkbookConnection.Refresh`. The listener set last is asked first, and the next one sees the `Cancel` it left. 20 answers of
  Excel 16.0.20729 are in tests/fixtures/query-events of calc-host-vba.
- A shape or text box shows the text of a cell (`Shape::text_link`, the file's `textlink`), on the page and in macros
  (`Rectangle.Formula`, `TextBox.Formula`, reached through `Selection`). The reference follows inserted rows, moved cells,
  renamed and copied sheets. A text given to the shape ends it.

To ask Excel: the names of queries and connections made from the same file twice, what `Delete` leaves behind, the settings
of a new query, what the first refresh does with cells in its way, and the defaults of a new sparkline group.

## 10l. How shapes look (dc-3zb90)

- `automation/shape_looks.rs` holds what a macro reads and sets of a shape's colours, gradients, shadow, crop and group. A
  child object (`ShadowFormat`, `ColorFormat`, `GradientStop`, …) is held by the shape's number and a `ShapeLook`.
- A colour is read from the shape, else from its style and the workbook's theme (`shape_colour.rs`, shared with the page).
  `ObjectThemeColor`, `SchemeColor` and `Brightness` write a theme colour, which follows a change of the theme.
- `BackColor` is the second colour of a gradient or pattern. Of another fill it is remembered until one is made, and is not
  saved.
- `Shapes.Range`, a name and `GroupItems` find the shapes inside groups, at their place on the sheet. A shape in a group is
  moved and sized there; its group keeps its own rectangle.
- `LockAspectRatio` counts for `Width`, `Height` and the two scale methods. `ScaleWidth` and `ScaleHeight` relative to the
  original size are for pictures only.
- Shapes, pictures and groups that came with the file are saved by changing the named elements only; what is not modelled
  stays as it was (`save/chart/stored.rs`).
- Refused: `TintAndShade` other than 0, `OneColorGradient`, `PresetGradient`, gradients from the title, `UserPicture`, glow,
  soft edges, reflection, compound lines, `Brightness` and `Contrast` of a picture from the file, `AutoSize = True` and
  `Shape.Locked`.

To ask Excel: the angle and stops of each gradient style and variant (variant 2 as the reverse of 1 is a guess), the values
of a new shadow, whether a new `RGB` keeps the transparency, `BackColor` of a solid fill, whether `Shapes("name")` finds a
shape inside a group, how nested groups count in `GroupItems`, and the error numbers.

## 10m. The box of a note (dc-3zb90)

- `Comment.Shape` is held by the note's cell and a `NotePart` (`automation/note_shapes.rs`), answered before the members of
  the sheet's own shapes. Its place, size and fill are the note's `NoteFrame`, its font that of the note's text.
- `TextFrame.AutoSize = True` gives the box one line for each line of the text, and again after each change of the text or
  its font. The widths are those of the notes on printed pages, so the box is near Excel's and not equal to it. A box that is
  given a size afterwards keeps that and fits no more.
- Saving rewrites the anchor, the fill and the fit in the VML of a note that came with the file; the rest of the box stays.
- The page draws the size, place, colours, size and marks of the text, not the name of its font.
- Refused: a picture as the fill (`Fill.UserPicture`), another `AutoShapeType`, `Line`, `Shadow`, `Placement`, alignment and
  `Select`. A note is not counted in `Shapes` yet, which it is in Excel.

To ask Excel: the size a note gets that fits its text, for a few texts and fonts; whether a size given later ends the fit;
the names and numbers of notes in `Shapes`; the answers of `Placement`, `Line` and `AutoShapeType` of a new note.

## 10n. Formats to find, and what recorded macros write (dc-3zb90)

- `Application.FindFormat` and `ReplaceFormat` (`automation/sought_formats.rs`) hold the members a program set, not a format.
  A cell has the format when each of them reads the same of the cell, and gets it when each is set there. `Range.Find` and
  `Range.Replace` take `SearchFormat` and `ReplaceFormat`. Without a text to look for, the search visits the empty cells of
  the used range too. `FindNext` looks for the text only. Refused: a text put into every cell with a format (`What:=""` with
  a replacement).
- `PageSetup.FirstPage` and `EvenPage` are the texts of those pages in the file (`print_members.rs`, named
  `FirstPage.LeftHeader`); their pictures are refused. `PrintQuality` is the file's `horizontalDpi` and `verticalDpi`.
- `automation/everyday.rs`: `PointsToScreenPixelsX` and `Y` count from a window at 96 dpi with ordinary headings, wherever the
  window really stands. `ActivePrinter` is remembered only: DNA Calc prints to a file or the browser's printer.
- `ChartObject.Placement` is the anchor's `editAs`, `PrintObject` and `Locked` of a chart or shape are `fPrintsWithSheet` and
  `fLocksWithSheet` of its `clientData`, changed in a stored drawing as well. Of a chart made here that stands by one cell,
  `Placement` gives the second one. The lock is kept in the file; protection of drawing objects itself is not enforced by it.
- A shape's hyperlink (`automation/shape_links.rs`) is the `a:hlinkClick` of its `cNvPr`. `Worksheet.Hyperlinks` counts those of
  the shapes after those of the cells; the order is a guess. On the sheet a click follows the link unless the shape runs a macro.
- Threaded comments (`automation/threads.rs`) are the review records the page shows, changed by the same preparations. The time is
  the local one. Not there: `Delete`, which the review records refuse as well, and `Author`, whose class isn't in the descriptor.
- `PivotField.VisibleItems` and `HiddenItems` are `PivotItems` with a filter. `PivotTable.ChangePivotCache` and `SourceData = `
  give the PivotTable a cache of its own, also where it is given that of another PivotTable; Excel shares it.

To ask Excel: what a cell without a fill or with an automatic colour is when a colour is looked for, whether `FindNext` keeps
the format, `What:=""` with a replacement, the values a new `CellFormat` reads, and `PrintQuality` without an index.

## 10o. Application.Run, file dialogs and the object behind a shape (dc-oxh8w, dc-4bn74, dc-3zb90)

- `Application.Run` from VBA hands the values themselves to the macro and back (`calc-vba/src/run_values.rs`): an array
  keeps its element type, an object its identity, a Single stays a Single. A caller outside VBA gives and gets the object
  model's values. A parameter of a declared type takes what VBA's own conversion makes of the value, or error 13. The
  macro gets copies: a change to a `ByRef` parameter doesn't come back.
- A macro's `GetOpenFilename`, `GetSaveAsFilename` and `FileDialog` show the system's own dialogs in the desktop
  program (`HostRuntime::show_file_dialogs`), and the macro gets real paths. In the browser the page asks for the files or
  the folder, and the macro reads the chosen files under the path that it is given.
- `Shape.OLEFormat.Object` and `Shape.DrawingObject` give the object of the older classes that the shape is, such as a
  `CheckBox` or a `ChartObject`. For a drawn shape
  `OLEFormat.Object` is its older object too, and only `progID` is error 438.

## 10p. Pictures of cells and charts, and what lies in a chart (dc-3zb90)

- `Range.CopyPicture`, `ChartObject.CopyPicture` and `Chart.CopyPicture` make a PNG picture. Excel keeps `xlPicture` as lines
  and text; ours has twice the pixels of the screen for it, and the screen's for `xlBitmap`. Cells are drawn by the painter of the
  PDF pages (`calc-page-export`, installed with `set_cell_painter`), with grid lines for `xlScreen` where the window shows them.
  A program without a painter or a chart exporter refuses.
- The picture is what `Worksheet.Paste` and `Chart.Paste` put down, until cells or objects are copied. It is not on the
  computer's clipboard.
- `Chart.Paste` puts the picture into the chart's upper left corner, smaller where the chart is. The usual way to write cells to
  a picture file works: `CopyPicture`, `ChartObjects.Add` of the same size, `Chart.Paste`, `Chart.Export`. It is called
  "chart" and lies at -4, -4. `Chart.Paste` of cells or of another chart is refused.
- `Chart.shapes` of the document model holds what lies in a chart (`c:userShapes`), read from files, drawn over the chart
  (`calc-chart-render/src/shapes.rs`) and saved (`calc-doc/src/save/chart/inside.rs`): shapes a file holds stay byte for byte, new
  ones follow them. A changed or moved one is refused.
- `Chart.Shapes` gives them to macros. A shape in a chart goes by a number that names its chart too (`chart_shapes.rs`), so every
  member of a sheet's shapes works on it, its place counted from four points inside the chart's frame (`INSET`), as Excel
  counts. It has no cells (`TopLeftCell` is error 1004), and its `Parent` is the chart. A shape that a file has in a chart can be read and deleted, not changed.
- A chart without any series is drawn blank, as Excel draws it.

## 10q. Closing the workbook whose macro runs (dc-oxh8w.75)

- `ThisWorkbook.Close` saves at once when SaveChanges is True. The workbook closes after the macro, with its
  `Workbook_BeforeClose`: the program looks at `HostRuntime::take_close`. The code that runs ends at the
  call (10v).
- The person is asked about changes when SaveChanges is left out and DisplayAlerts is on, when a workbook to save has no file, and
  always for a Guarded macro. `Workbooks.Close` closes the others first.
- A page in a browser has no window to close and refuses, as for `Application.Quit`.

## 10r. Parts of a cell's text, and ranges of several areas (dc-3zb90)

- `Range.Characters(Start, Length).Font` reads and sets the font of a part of a text. The stretches (`TextRun`) are read from the
  cell's record in the file, `<is>` or a shared string (calc-doc `rich_text.rs`), and a change writes the record anew with its own
  `<is>`. A stretch without a font follows the cell. `Font.Bold` of a cell whose stretches differ is Null.
- A font for the whole cell reaches every stretch, Clear Formats leaves one look, `Characters.Text`, `Insert` and `Delete` keep the
  looks of the other letters, and a copied or sorted cell takes them along. A number, or a text that a formula gives, has one look:
  setting a part is error 1004. A text with phonetic guides refuses, since they would be lost.
- `WorkbookCell::pieces` (1.85) gives a view the text in pieces, each with its whole look. The worksheet, the printed page and the
  PDF draw them, and raised and lowered letters too, also where the whole cell has them. An `.xlsb` file gets a rich-string record, and a cell style gives the text one look again.
- `Insert` and `Delete` of several areas work from the last to the first; areas that overlap are error 1004. `Intersect` meets every
  area of each range with every area of the next. `Range.ListObject` is the table of the first cell. A sort from left to right
  refuses merged cells, tables, arrays, notes and links in the range. In Excel a row grows by itself for a larger letter in a part of a text; here it doesn't.

## 10s. Forms controls: fonts, lists and what is off (dc-3zb90)

- Only a button's caption has a font and a place (`ControlLook`). The hidden shape in the sheet's drawing says them, then the
  legacy drawing's `font` element; `textHAlign` and `textVAlign` of the ctrlProp part come before the shape's own. Excel draws a
  button by that shape even where nothing else in the file says a font. A caption keeps one font: a changed one replaces the parts.
  The page wraps a caption, the PDF does not. The font element that this program writes for a button without one has the colour
  `auto`, which no other font here has.
- A list or combo box without an input range holds its own items (`ControlList`, `itemLst`): `AddItem`, `RemoveItem`,
  `RemoveAllItems` and `List` change them, and take the input range away. `MultiSelect` and `Selected` choose several, stored in
  `multiSel`; the linked cell then stays as it is. `Enabled` is `controlPr disabled`: the control is grey and does nothing.
- `CommentThreaded.Delete` removes the thread, or the one reply it is called on. `Range.Clear`, `ClearComments` and `ClearNotes`
  remove threads as well as notes; whether Excel's `ClearNotes` does is still to be asked.
- `ThisWorkbook.Close` names the workbook to the program by the number of its open file, not by the one Automation uses.

## 10t. Whole collections, scenarios, drawn shapes and slicers (dc-3zb90)

- `CheckBoxes.Value = xlOff`, `TextBoxes.Delete` or `Shapes.Range(...).Fill.ForeColor.RGB` reach every member (`object_sets.rs`). A
  value read from several members of an old collection that differ is error 1004; a `ShapeRange` answers a number for it, such as
  -2 or -2147483648 (`mixed`). The changes of one call are one step to undo. The old classes are made from their shapes
  (`drawing_class`): `Rectangle`, `Oval`, `Line`, `Arc`, `TextBox`, `Drawing` for a freeform. Their `Interior` and `Border` are the
  shape's fill and line (`old_look_member`).
- Scenarios (`scenarios.rs`) keep their cells, values, comment, owner and protection in the sheet's `<scenarios>`. `Show` writes the
  values as typed entries, and neither `Add` nor `Show` takes a cell with a formula. `CreateSummary` is refused.
- `AddPolyline`, `AddCurve` and `BuildFreeform` (`freeforms.rs`) make one `custGeom` path in the box around its points; a path that
  ends where it began is closed, and another has no fill. A curve whose handles Excel chooses (`msoSegmentCurve` with
  `msoEditingAuto`) is refused: its rule is not known.
- Slicers (`slicer_objects.rs`) are those of tables and of PivotTables. What is chosen in a table's is the filter of the table's column, so a slicer has nothing of
  its own to choose. `SlicerCaches.Add2` makes a cache that lives in the session only until its first `Slicers.Add`, because the file
  has no cache without a slicer here. Those of a
  PivotTable choose among the items of its field, and Excel's answers of 26 December 2026 are the test (`pivot_slicers`): a field
  that is not there is error -2147319765, a calculated field -2147418113, a second cache of a field 1004. A cache can serve several
  PivotTables of one source (`SlicerPivotTables`). The newest PivotTable of a sheet is `PivotTables(1)`.
- Excel 16.0.20729 answered 219 questions about 10j to 10t on 26 December 2026. The answers that DNA Calc gives too are
  `sheet_answers.txt`; the list of the others, with the reasons, is in
  `/mnt/project-files/object-model-coverage/sheets-objects/differences.md`.

## 10u. Where the parts of a chart stand, trendlines, and members under older names (dc-3zb90)

- `Left`, `Top`, `Width` and `Height` of the title, the axis titles, the legend, the plot area (`Inside...` too), the axes, the points
  and the data labels come from the drawing itself: `calc_host::chart::set_chart_measurer` takes `calc_chart_render::places`, which
  the page, the desktop and `dnacalc` install. Without it the members are refused. A place that someone chose is the file's
  `c:manualLayout` (`Chart::element_place`); a moved data label is `ChartLabels::moved`, a distance from its own place. A part is
  kept inside the chart, so a macro makes the plot smaller first and moves it then. The numbers are not compared with Excel yet.
- A trendline's equation and R² are worked out in `trendline.rs` and drawn beside the line. Trendlines of a file change in place, one
  by one; only their color is not written.
- A point has a marker of its own in `ChartSeries::point_markers`, and it goes with its cell when rows are hidden.
- `Range.NumberFormat` for one cell widens a column of the standard width as Format Cells does (`number_width.rs`).
- Excel extends a member by giving the new form the old name and a new number, and the old form becomes `_Sort`, `_SaveAs` or
  `__PrintOut`. An add-in built for an older Excel calls the old number. `Call::newest` turns such a call into one of the newest form
  where the old one has no handler of its own; the old forms lack only parameters at the end.

## 10v. Pictures in headers and footers, and a macro that closes its own workbook (dc-3zb90, dc-oxh8w.75)

- `PageSetup.LeftHeaderPicture` and the other five, also of the first and the even pages, are `Graphic` objects
  (`header_pictures.rs`). A picture is in `PageSetup::pictures` under its place (`LH`, `CFFIRST`...); in the file it is a drawing of
  its own, named by `legacyDrawingHF`, and not that of the notes and controls. It shows only where the text has `&G`. Preview,
  printing and PDF draw it, behind the cells where it reaches down to them.
- `&Z` is the folder of the file, `&P+2` a page number moved up, `&K01+040` a color of the theme with its shade.
- In Excel the code goes with its workbook. When a macro closes the workbook it is in, nothing after the `Close` runs, also not in the
  procedures that called it, and no `On Error` sees it; a program that started the macro gets 0x800A9C68, as after `End`.
  `calc_vba::events::end_running_code` does this from inside a call. The workbook itself closes when the run has ended. An
  `Application.Run` of a macro that ended this way ends its caller too.

## 10w. Quick Layouts (dc-3zb90)

- `Chart.ApplyLayout` puts the parts of one of the ribbon's Quick Layouts on a chart, and takes away those that the layout doesn't have
  (`chart_layouts.rs`). The 70 layouts are the table `chart_layouts.txt`, made from what Excel answered; a number too high is error 5.
  What stays keeps its text and look. The kind of the chart, or the second argument, says which list counts. Stacked columns and bars
  keep their overlap. The trendlines that some layouts of scatter charts add are not in yet, and radar charts can't be made by a macro.
- `ChartStyle`, `ChartColor` and `ClearToMatchStyle` are refused.

## 10x. Chart styles, and colors in charts (dc-3zb90)

`Chart.ChartStyle`, `ChartColor`, `ClearToMatchStyle` and `Shapes.AddChart2` dress a chart in one of Excel's styles.
`calc-host/src/chart_styles.txt` has a line for each style of each family of charts (201 and up), read from charts that
Excel 16.0.20729 saved; the older styles 1 to 48 are made by rule in `chart_styles.rs`. `chart_style_answers.rs` asks 318
styled charts of the macro's side and compares them with Excel's answers; `known-differences.tsv` lists the parts that still
differ (shadows, which are neither drawn nor answered; gaps and overlaps of charts without columns).

- Colors in the chart model are `RRGGBB` or a color of the theme with its modifiers (`accent1+lumMod=60000+lumOff=40000`).
  A gradient or a pattern is a `ChartGradient`; a pattern has its preset and two colors. The modifiers of a color work on
  whole numbers without rounding between them; only the outcome is rounded to 8 bits, half down (50% gray is 7F7F7F).
- What a person changed stays when another style is chosen. What was as its style made it changes. `ClearToMatchStyle`
  takes all of it back.
- A part that looks as its style says answers `ObjectThemeColor` 0 and `Transparency` -2147483648. Without fill or line it
  answers `RGB` 0, theme -2, `Visible` -1 and `Weight` -2147483648. A color that a macro set answers its own.
- `RGB` of a gradient is that of the stop listed first; a pattern answers like no fill. `Brightness` is told only when
  `lumMod` and `lumOff` alone make the color.
- A pie answers for its series what its first slice has. Labels and axis titles that are added later take the style's letters.
- A marker that the style gives reads as -4105, automatic. A radar chart has no axis of categories (`HasAxis(1)` is False).
- `Scenarios.CreateSummary` writes its sheet from B2 on; the words, bold cells and gray cells are Excel's.
- The equation of a trendline leaves out a term that is exactly nothing (`y = x^2`).

## 10y. Rows that grow with their letters (dc-3zb90)

A row that nobody gave a height follows its largest letters and its lines (`row_growth.rs`), and shrinks back when they go.
A line is `size * 1.3` points, up to a whole pixel (26 points gives 33.75, wrapped text a multiple of its line). Such a row
is `best_fit` in the model and is saved with `ht` but without `customHeight`, as Excel does. A row whose height a person or
a macro set stays; `AutoFit` takes that back. Merged cells don't count. A format for more than 2,000 rows at once leaves
them. Text with a line feed that a macro enters turns `WrapText` on.

- Differences from Excel that stay: places and sizes of controls and buttons in whole pixels, the closing point that Excel
  adds to a freeform that ends where it began, and `Window.Split = True` after both splits were taken away.

## 10z. Cell styles that change, and the looks of labels and data tables (dc-lj4j5, dc-3zb90)

- A style can change while cells have it, also one that the file holds, such as Normal (`change_style` in actions.rs). A cell
  follows in every part of its format that is not its own: the parts whose `apply` flag is off and whose value is the style's.
  Giving a cell a style leaves the flags off for what the style has, and on for what it leaves to the cell. The save writes the
  changed `cellStyleXfs` and `cellXfs` records in their places (`amend`).
- A built-in style that the workbook lacks enters it when `Styles("Good")` asks for it.
- The formats 41 to 44 of the Comma and Currency styles are the region's (`accounting` in format.rs), since many files name
  them without their codes.
- `Worksheet.SaveAs` activates the sheet and saves the workbook; as a text file it writes that sheet.
- Data labels have a fill and an outline of their own (`ChartLabels::paint`), drawn behind the text; those of the series are
  given to its single labels too. A chart's data table keeps its font and lines (`table_changes`).
- `Series.FormulaR1C1` converts each reference of the formula and leaves texts and array constants alone.

## 10za. Conditional formats as recorded, DisplayFormat and Range.PrintOut (dc-3zb90)

- A data bar is rewritten whole when a macro changes one of its parts (`BarRule`, `VisualRule::DataBarAt`): thresholds,
  lengths, colors with theme and tint, and the Excel 2010 extension (fill, line, axis, values below zero, direction). A bar of
  Excel 2007 gets the extension when a part is set that only the extension has; until then it looks the same.
- Because the rule brings all of its extension along, a worksheet with such a bar takes inserted and deleted rows, and the bar is
  copied, cleared and deleted like any rule (`has_unheld_extension` names the rules that still can't be). Formulas for the ends of
  a bar stand twice in the file and move in both places (`with_formulas`).
- `DateOperator`, `Text` and `TextOperator` put another test in the place of the rule, which keeps its priority and format.
  `FormatCondition.Modify` keeps the format, but the rule goes last.
- `DisplayFormat` gives what a rule gives the cell, else the cell's own (`shown.rs`, key `ShownFormat`). Its borders are refused
  where a rule may reach the cells.
- `Range.PrintOut` and `PrintPreview` ask the page for the cells (`Service::Print`, `Service::Preview`), as Print Selection does.
- A condition that asks for cells of another sheet, or a text rule with a cell in it, stands only in the worksheet's
  extension list (`x14:cfRule`), with its format inside. It is a rule like any other here (`ConditionalRule::format`), and a
  save puts it back there. Given another format, it becomes a rule of the worksheet. (27 Dec 2026)

## 10zb. Gradient fills of cells (dc-3zb90)

- `Interior.Pattern` 4000 and 4001 fill the cells with a gradient; `Interior.Gradient` is its `LinearGradient` or
  `RectangularGradient`, with `ColorStops` in the order of their places (`formatting/gradient.rs`, objects by `RangeEdge` with the
  stop's number). A change reads the gradient of the first cell and gives every cell of the range the result
  (`InteriorPatch::gradient`). A color or a pattern takes the gradient's place.
- Compared with Excel in 10ze. `Style.Interior.Gradient` is refused.

## 10zc. The workbook's theme (dc-3zb90)

- `Workbook.Theme` gives `ThemeColorScheme` and `ThemeFontScheme` (`automation/themes.rs`). A change is `StyleChange::Theme`: the
  style table holds the theme that took the place of the file's (`StyleTable::theme`), so Undo and the page follow it, and
  `HostState::theme_colours` and `theme_typeface` answer from it for cells, charts and shapes alike. Fonts with a `scheme` get the
  new typeface.
- A save writes only the colors and typefaces that differ (`save/theme_part.rs`), or a theme of its own in a workbook without one.
- `Load` reads a color or font scheme from a file, and `ApplyTheme` both, from a theme file (.thmx), a workbook or a theme's XML. The
  workbook keeps its own effects then. Refused: typefaces for East Asian and complex scripts, effects.
- Not yet compared with Excel: the errors, and whether cells follow a changed typeface at once.

## 10zd. The palette, macro sheets, and shapes that fit their text (dc-3zb90)

- `Workbook.Colors` reads and changes the 56 colors that `ColorIndex` names, one or all, and `ResetColors` takes the workbook's own
  away (`StyleChange::Palette`). The file has the eight basic colors before them.
- Macro sheets of Excel 4 are in `Sheets` and `Excel4MacroSheets`, not in `Worksheets`, and have `Type` 3.
- `TextFrame.AutoSize` and `TextFrame2.AutoSize` 1 give a shape the size of its text (`ShapeBody::fit`, `a:spAutoFit`), again after
  every change of the shape (`fit_shapes` in shapes.rs). A shape that breaks its lines keeps its width. The sizes come from widths
  and line heights of common typefaces, not from the fonts. Text that fits its shape is
  read and kept, not made.

## 10ze. Formats against Excel's answers of 26 December (dc-3zb90)

- `calc-host-vba/tests/format_answers.rs` asks what Excel 16.0.20729 was asked, in the region South Africa: conditional formats (771
  lines), cell styles (32), fills and automatic formats (1,924). What still differs stands in the `.known.txt` files beside the
  answers. Most of it is widths and heights that depend on a font's own measures.
- `Range.AutoFormat` applies the formats of `auto_formats.txt`, made from Excel's answers: each names the look of the
  heading, the first and last column, the body and the total by the place of the cell (`formatting/auto_format.rs`).
- The width of a column in points follows the Normal font: `font_measures.rs` holds the digit width and row height that Excel uses
  for common typefaces and sizes. Another Normal font changes the standard width and the heights of rows without their own.
- `ColorIndex` of a color outside the palette is the nearest by hue, saturation and brightness among the colors that Fill Color
  offers (`color_index` in interior.rs). `Color` of a font, a fill and a border is a Double.
- Tints are held in 32,767ths, so 0.4 reads back as 0.399975585192419.
- A text rule may have a formula in place of the text. It counts from the active cell, while the formulas of the other rules and of
  data validation count from the first cell of the range.
- Properties that a rule doesn't have, such as `Operator` of an expression, are error 1004; a value out of its choices is error 5.
- `NumberFormatLocal` changes the separators of the code to those of the region (`format_code_separators`); languages with their own
  letters for dates are refused where the code has letters.

## 10zf. AutoFit, Clear and tables without a range (dc-igr0p, dc-oxh8w, dc-3zb90)

- `Columns.AutoFit` measures every cell that has a width of its own, also shrunk, indented, raised, justified and filled ones and
  those that a conditional format makes bold (`fit_samples` in calc-skin-host query.rs). Wrapped text keeps the breaks it has at the
  present width. Turned text doesn't widen a column here yet, and rows with turned text are refused.
- `Range.Clear` takes tables that lie in it whole along, and keeps the headings of a table that it covers in part
  (`clear_range` in mutation.rs). A range with sparklines is refused.
- `ListObjects.Add` without a range takes the selection, or the region around the active cell when only one cell is selected.
- Questions for Excel about these are written (FitClearQuestions) and not answered yet.

## 10zg. Shape styles and effects (dc-3zb90)

- A style preset (`ShapeStyle` 1 to 77, 10001 to 10042 for lines) is a reference to the fills, lines and effects of the
  workbook's theme with a color. `calc_doc_model::ThemeFormats::dress` gives a shape what its style says and the shape does
  not, for drawing and for what the members answer; the file keeps the reference. A workbook without a theme part uses
  `load/office_formats.xml`.
- Glow, soft edges and reflections are `Shape.effects`, with their XML in calc-doc `save/shapes.rs`. The page draws them as
  SVG filters (`DrawnEffects`).
- `PickUp` keeps the look of a shape for `Apply`, without the text; it lasts for the session.
- A shadow's offset is held as distance and direction, so Excel answers 2.079952 where a macro may expect 2.08.
- Not there: 3-D settings (`ThreeD`), the effects of text, `SetShapesDefaultProperties`.

## 10zh. The parts of charts against Excel's answers (dc-3zb90)

- Excel answered 6,889 questions about 22 kinds of charts on 26 December. Most members answer for every kind, also where the
  kind has no use for them (a column chart has a `SplitType`). `automation/chart_settings.rs` holds those.
- What the file has an element for but nothing is drawn by is text in `Chart.settings` and `ChartPlot.settings`, by the
  element's name; `save/chart/details.rs` writes it. A setting that the kind of plot has no element for lasts until the
  workbook is closed, as in Excel.
- `Select` works for series, points, labels, legend entries and keys, trendlines and error bars; `Selection` is that object.
- A `LegendKey` is the series, point or trendline it stands for.
- Labels turn (`Orientation`), also a single one. `xlVertical` (letters below each other) is refused.
- 5,259 answers are equal. Refused: a shadow of a series, a point or labels; fonts, size and place of legend entries and keys;
  `PictureType` and the pictures of columns. Series lines are saved, not drawn. `Rotation` and the like of a flat chart are not saved.

### 10zi. AutoFit, turned text, and what Clear takes along (26 Dec 2026)

Excel 16.0.20729 answered 171 questions about AutoFit and Clear and 1,571 about turned text, decimals and fonts.
`calc-grid-draw/src/fit.rs` measures for programs, `apps/dna-grid/src/autofit.rs` for the page; both use
`TurnedText` in `calc-session-types/src/metrics.rs`. The 462 sizes in Aptos Narrow 11 are a test
(`excel-20729-turned.tsv`) and all equal to the pixel.

- `d` is the pixels of a digit in the cell's font and `q` is `d / 4` rounded up. The margin beside a text is `2q + 3`
  pixels. A long text gets a pixel more for every four digits of the Normal font after the second.
- Turned by an angle from 1 to 89 degrees, with `ink` the text without a margin and `line` the pixels of a row: the
  width is `round(ink cos + line sin)` with the margin and the pixels of a long text; the height is
  `round(ink sin + line cos) + 1 + 2 round(q sin)`, and 2 more for a number.
- At 90 degrees the column is `line + 2q + 2` wide and the row as high as the upright text is wide. Letters below each
  other: `line + 2q + 1` wide, a line for each letter and 2 pixels high.
- A number with decimals in General is 3 pixels wider than its characters. A line break or a tab in a cell that does not
  wrap takes 6. An indent is 9 pixels a level.
- Columns are fitted to the texts of hidden rows too, and a hidden column that is fitted shows again. In a column
  narrower than the usual width, a wrapped text is measured as in the usual one.
- Superscript, subscript and the accountant's underlines make the row higher (16.5, 18 and 17.25 points for 11 points).
  Rows grow by themselves for them and for turned text (`row_growth.rs`, which estimates the width of letters from
  Aptos Narrow).
- `Clear` takes the filter of a list that is cleared whole and the sparklines of its cells; headings of a table that is
  cleared in part get their usual names. `Cells.ClearContents` takes the tables.
- `ListObjects.Add` without a range uses what is selected on that sheet, also when another one is in front, and the first
  of several areas. One column of nothing but text has no heading.
- Not as in Excel: wrapped text that is also turned (Excel wraps it at the height of the row), and letters of sizes and
  fonts that are not installed here.

### 10zj. The cells of PivotTables (26 Dec 2026)

`Range.PivotCell`, `PivotField`, `PivotItem`, `PivotTable` and `LocationInTable` are in `automation/pivot_cells.rs`, with the
row and column lines of a cell. Excel 16.0.20729 answered for every cell of twelve layouts; `format_answers.rs` replays them
(`fixtures/format-answers/pivot-cells`), and all of them are equal. What one would not guess:

- `Range.PivotTable` answers only inside the table and its filters, `PivotCell` as well, else error 1004.
- A cell's `PivotCellType` says what stands there, `LocationInTable` where: the caption of values on columns is a
  `xlPivotCellPivotField` at `xlColumnHeader`.
- `RowItems` and `ColumnItems` hold the items from the outermost field to the cell's own, none for a grand total.

### 10zk. Features that nobody uses here, and passwords (26 Dec 2026)

`automation/plain_facts.rs` is a table of what Excel answers for shared workbooks, mailers, document servers and the like in a
workbook that has none of them. Setting one to the value it has is let through; another value is refused by name. A workbook
gets a password to open with `SaveAs` or `Workbook.Password`, and `Workbooks.Open` takes one. The file is encrypted as Excel
does it (AES-256, 100,000 rounds). `Workbook.Password` reads as eight stars, whatever it is.

### 10zl. Links to other workbooks (dc-z273c, 26 Dec 2026)

A formula that names a workbook by its file (`='[Prices.xlsx]Sheet1'!A1`) makes a link, whoever enters it. The formula is held
with the link's number, as in a file, and shown as Excel shows it: `[Prices.xlsx]Sheet1!A1` while that workbook is open,
`'C:\Data\[Prices.xlsx]Sheet1'!A1` while it is closed (`shown::book_names`).

- The values of a link are no part of what was authored: `ModelRoot::with_external_books` replaces them within a revision, so
  they are not undone, and following them leaves the workbook saved. `Workbook.UpdateLink` marks it as changed.
- `linked_books.rs` takes them in. While the source is open they follow: a macro's call on the linked workbook, and each
  picture a page takes, first look whether the source has another revision or other results (`links_behind`). A link that came
  with a file does so only where the workbook's formulas may reach outside.
- A closed workbook is read when a macro that may read files enters the formula, and by `UpdateLink` and `ChangeLink`. Where
  nothing is known of it, the formula gives #REF!, as in Excel once the person closes its file window.
- A link made here holds whole sheets while the workbook is open; a save writes the cells that formulas read
  (`trim_links`, `calc-doc save/external_links.rs`).

Not there yet: a person's formula to a closed file asks for no file; names of another workbook (`[Book.xlsx]!Rate`) make no
link; FORMULATEXT shows the link's number.

### 10zm. Pictures of shapes, and a chart as a page (26 Dec 2026)

`CopyPicture` of a Shape, a Picture or a group, and `Chart.ExportAsFixedFormat`, draw one object alone: `PagePart::Object`
(calc-host page_export.rs) names it, `object_as_page` (calc-skin-host query.rs) makes a page that holds only it, and
calc-page-export draws it. A turned shape's picture is as large as its corners reach. A chart's PDF is one landscape page with
margins of 0.7 and 0.75 inches, and the chart keeps its proportions; how Excel fits it on the page has not been asked.

### 10zn. The macros of a workbook, and the VBA editor (26 Dec 2026)

`Workbook.VBProject` and `Application.VBE` give the objects of the library VBIDE: the project with its components, code
modules, properties, references, and the editor's windows and panes. The types are in `descriptor/vbide.json`, the handlers in
calc-host `automation/macro_code.rs`, and what a module's text says (procedures, declarations, Excel's spacing of entered
code) in `automation/module_text.rs`. Where VBIDE and Excel both have a type of one name (`Window`), a handler is registered
with `Handlers::on_in`.

- **Who may.** A macro at the level Unguarded, and only after the person allowed it (`HostRuntime::set_macro_code_access`, from
  `Operation::SetMacroCodeAccess` or `dnacalc run --macro-code-access`). Everything else gets Excel's error 1004,
  "Programmatic access to Visual Basic Project is not trusted". The setting belongs to the program, as in Excel, not to a workbook.
- **What is changed.** An `OpenCode` for each workbook holds the project as calcvba-office reads it. A change is made on a copy,
  written as the bytes of `vbaProject.bin` and put into the workbook, so a save has it and a change that fails changes nothing.
  A workbook without macros gets its first project this way, with a code name for each sheet. A copied sheet or a new one gets
  its module when the project is next asked for.
- **When changed code runs.** `ChangedCode` (automation/books.rs) notes the changed modules. The next call that is not a read
  prepares the project again (`BookFactory::renew`), as VBA compiles changed code only when something asks for it. A
  workbook whose macros are not running takes the new project whole, and its module variables start empty. A workbook whose own
  macro is running keeps that project and its variables: only the changed modules run in a second project beside it, until
  the macro ends. A file whose macros the person has not allowed does not get to run through a change.
- **UserForms.** `VBComponents.Add(3)`, `Import` and `Export` (`.frm` with `.frx`), `Remove`, `Properties` and `Designer`:
  `automation/form_design.rs` gives the types of the library MSForms over the design in `vbaProject.bin`, which CalcForms reads
  and writes (`calcforms-designer`, `calcforms-formfile`, as in the Forms Designer). A control has the members of its class and
  those of `IControl`, which the type library lists apart (`ObjectModel::own_members`). A design holds hundredths of a
  millimetre; lengths are read rounded to a twentieth of a point.
- **A form that the running macro made.** It is part of the changed project, and the macro runs in the one before the change. A
  project whose code names both `VBComponents` and `UserForms` asks the changed project for a form it does not know
  (`with_written_forms` in calc-vba `calcforms.rs`), and gets the form itself, an object of another project (below). `Show` waits for
  the person as any macro does.
- **Objects of another project.** `Set t = Application.Run("Addin.xlam!NewThing")` gives the instance itself, so `Is`, collections and
  arrays need nothing special. An instance runs only in the session that made it. When a macro calls one of another session, CalcVBA
  asks for a stand-in (`calcvba_runtime::stand_in`), and calc-vba `stand_in.rs` makes each call an `Application.Run` of a helper in
  the project that made it (`CalcVbaObjects`, hidden from the editor and from lists of functions). So the call has that project's rights, lends its workbook
  and may wait for the person. ByRef arguments come back. `Workbooks("Addin.xlam").Greets` and `Worksheets("Data").Total` reach the public
  procedures of the workbook's or sheet's own module the same way. An object of the Excel library that another project gives answers
  through the object model of the project that uses it (`ModelObject::here`). Not there: more than 10 arguments, named arguments,
  `WithEvents` of a class of another project. After its workbook closed, a call gives error 424 (not measured in Excel).
- **`As MSForms.TextBox`.** In a project with forms these names are the classes of CalcForms, which run a form, and an object of a
  design is none of them. In a module that names `.Designer` such variables hold any object (`design_variables`).
- **What Excel does and one would not guess** (16.0.20729, 27 Dec 2026, 2,013 answers in `fixtures/form-design`; `known.txt` has
  the 89 that differ). A control that a macro adds to a design has no caption. `Controls` lists them in the order in which they
  were made, wherever they lie. The code and the design that a macro adds are open at once. Importing a form whose name is taken
  fails with 60061, where a module takes another name. `Controls.Remove` with a name gives error 13; ours removes the control,
  as Microsoft documents it. `Properties("Font").Value` is a `Properties` of its own there, and the font here.
- **The editor's windows** (`automation/macro_editor.rs`). There are none: what a macro does with a pane, a window's place or the
  active project is remembered and answered, and nothing shows. `Addins` and `LinkedWindows` are empty.
- **A reference to another workbook's project** (Tools > References to an .xlam). Each project keeps its own session. The project that
  refers is compiled against a stand-in of the other (calc-vba `shared_projects.rs`): its constants, enumerations and types, and
  for each public procedure and variable of its standard modules one that calls `Application.Run`, which opens the other file
  at the first call when it is not open. A project that can be referred to gets a function `CalcVbaEntry_Name` for each of them, which gives back
  the result and the arguments, so ByRef arguments come back. Its classes are `Object` there. Not there: a user-defined type as an
  argument (error 13), more than 20 arguments of a ParamArray. The source comes from the open workbook, or from the file unless the macro is Guarded.
- **Events of Office and of the editor.** `WithEvents` of `Office.CommandBarButton` (`Click`), `Office.CommandBarComboBox` (`Change`),
  `VBIDE.CommandBarEvents` (`Click`) and `VBIDE.ReferencesEvents` (`ItemAdded`, `ItemRemoved`); COM add-ins hear the same. They travel as
  `DocumentEvent::BarPressed` and `Reference`, and `object_events` says who hears them and with what. `EnableEvents = False` does not stop them. As
  Office documents it, a press is told to the listeners of all controls with the same Id and Tag. The events come before the macro of
  `OnAction`, which `CancelDefault = True` keeps from running, and `ItemRemoved` before the reference goes. That order was not measured in Excel.
- **Not there.** Pictures on a design, the members
  for projects of Visual Basic itself (`SaveAs`, `VBProjects.Add`: they fail as in Excel). `CodePanes` lists every module, where Excel counts
  those that were opened.

Tests: `macro_code` in calc-host-vba tests/format_answers.rs replays Excel's answers, `macros_write_macros` runs whole macros. For forms:
`macros_build_forms`, `a_macro_asks_with_the_form_that_it_made` and `form_questions` in tests/ordinary_macros.rs.

### 10zo. Keys that a macro presses (26 Dec 2026)

`Application.SendKeys` and VBA's `SendKeys` are one member: `automation/send_keys.rs` reads Excel's notation and keeps the keys in the
runtime. The next frame of a person's page takes them as `ViewRequest::PressKeys` (contract 1.96), when the macro has ended or waits at a prompt.
`Session::press_sent_keys` presses them one at a time, because a key may open the dialog that the next one is for: in the open dialog
or form, else behind the keys of the worksheet. `Wait` changes nothing. This is on purpose not Excel's: the keys never reach another program, not
even on Windows, and never the dialogs that say what macros may do. Text the notation does not allow gives error 5, a Guarded macro error 70,
and a host without a page "not available". NumLock, CapsLock and ScrollLock are the person's and are left alone.
`xlcSendKeys` stays refused.

### 10zp. Charts in space, pictures as fills, macros named by On properties (26 Dec 2026)

Compared with Excel 16.0.20729 unless it says otherwise.

- **3-D charts.** `ChartType` makes columns, bars, lines, areas and pies in space. `InSpace` (chart_design.rs) makes the flat
  chart and raises it, with the view that Excel writes for each kind; `save/chart/space.rs` writes the file. Exploded pies and
  stock charts go the same way. Surfaces, cylinders, cones and pyramids stay refused.
- **Floor and walls** are `ChartElement::Wall`. A pie in space has them too. A flat chart gives the objects, and each of their
  members fails with 1004. `Chart.Walls` is both walls: what is set on it goes to each.
- **A chart that becomes another one.** A chart of a file is written as a new part when its kind changes. `renewed_charts` in the
  application's state leads the objects a macro holds to that part (`of_renewed_chart`).
- **Fills.** `UserPicture` keeps the picture in the file and in copies; a missing file is error 440, a line error 5. `PresetGradient`
  has the 24 tables that Excel writes, and `PresetGradientType` names one by its stops.
- **`Decorative`, `BlackWhiteMode`** are kept and saved. Nothing draws the second.
- **`TextEffect`** is the shape's own text. `AddTextEffect` stays refused: its letters have effects that a text run doesn't hold.
- **`ChartWizard`** takes the galleries and formats that were measured, and refuses the others.
- **`OnSheetActivate`, `OnSheetDeactivate`, `OnEntry`, `OnDoubleClick`** (registered_macros.rs) name a macro as `OnCalculate` does. An
  unset one reads Empty. Excel ran none of them for what a macro does. That they run for the person, the sheet's own before
  the workbook's and the application's, follows Microsoft's description and is not measured.

### 10zq. A followed link (26 Dec 2026)

`Worksheet_FollowHyperlink`, `Workbook_SheetFollowHyperlink` and `Application.SheetFollowHyperlink` run in that order after a
person followed the link of a cell: the page first goes to the place, or hands the address to the browser, and then tells the
runtime (`TellLinkFollowed`, contract 1.97), only where `HeardClicks::links` says that somebody listens. `Hyperlink.Follow` in
a macro tells them too, with the new selection already there. A `HYPERLINK` formula and the link of a shape tell nobody (all
from Excel 16.0.20729).

### 10zr. What the person has selected (26 Dec 2026)

`Selection` and `ActiveChart` know the drawing objects that a person selected on the page, and the page shows what a macro
selects. The one place for it is `selected_drawing` in the application's state, with the window's `embedded_chart`:
`HostRuntime::select_objects` writes it for the page, `selected_objects` reads it. A chart that a person selects gives its
`ChartArea`, as a click on its area does in Excel; that part is not measured. A range that is selected again after a chart
raises no `SelectionChange` when its cells are the ones selected before.

### 10zs. Events of charts (26 Dec 2026)

`Activate`, `Deactivate`, `Select` and `Resize` reach a `WithEvents` variable that holds a chart, the module of a chart sheet, and
a listener in an add-in (`ChartEvents`). In the workbook's own project only: a variable of another project hears nothing yet. The
other events of `ChartEvents` are refused by name when the variable is set, and in the module of a chart sheet.

- `HostSession::notify_active_chart` is the one place that tells them. Excel tells the active chart `Deactivate` and `Activate`
  each time a macro selects it or a part of it, also when it was active already. `Select` follows when the part is another one
  than the last one of that chart; a chart that was never active had none, so its first `Activate` is followed by `Select 2,0,0`.
- A handler finds the new selection in `Selection`. `SelectionChange` of the sheet comes before `Deactivate` of the chart. Between
  two sheets the chart hears between `SheetDeactivate` and `SheetActivate`.
- `Chart.Deselect` changes nothing that a macro can see. `Resize` comes after a new width or height.
- Not done: Excel makes a chart active again when its sheet comes back, `Calculate` and `SeriesChange`, and the events of the mouse.
- `Select` names a part by `XlChartItem` and two numbers (`chart_item`, automation/chart_elements.rs).

### 10zt. Chart sheets and protection (26 Dec 2026)

A chart sheet answers as a sheet: it is copied, moved, protected, hidden and named, and a `Chart` may be the Before or
After of any sheet. `calc-host-vba/tests/fixtures/chart-sheets` holds the questions and Excel's answers, which the test
`chart_sheet_questions` replays; `known.txt` lists the five of 421 that differ. What one would not guess:

- `UserInterfaceOnly` stays with the sheet. A later `Protect` that leaves it out takes it over from the last one, also
  after an `Unprotect` (`AppState::person_only`). It is not saved.
- `UserInterfaceOnly` does not open a chart. While drawing objects are protected, a macro is refused every setting of a
  chart with -2147467259 (type, titles, legend, scales, the colors of `Interior`), but `SetSourceData`, what `Format`
  gives, `Name` and `Tab.Color` work. `Shape.Duplicate` and the caption of a button are refused too.
- Under full protection a macro still moves, colors, names, hides and shows shapes. New ones are 1004; deleting one and
  changing its text are -2147024809. A control that writes to a locked cell leaves the cell alone, without an error.
- The page of a chart has no gridlines, headings, order or titles: `PageSetup` answers `CVErr(2042)` for them, and 1004
  for the fit to pages and the print area. A chart on a worksheet has a `PageSetup` as well (`ReportItem::ChartPage`).
  Excel takes every value and keeps the direction, the scale and the headers. Ours last until the workbook closes, and
  nothing prints by them.

The rules are in `automation/protection.rs` (`guard_objects`), one place for every shape and chart member.

### 10zu. The texts of Power Query (26 Dec 2026)

`Workbook.Queries` lists, adds, renames, changes and deletes the queries of the `DataMashup` item, and saves them with the
workbook (`calc-doc` `mashup.rs`, after [MS-QDEFF]). Nothing here runs one: `Refresh` is refused by name. The test
`workbook_query_questions` replays Excel's answers.

- All queries are one text, a section of M. A formula that is not M would make every query unreadable to Excel, so Excel
  holds it as `#!"..."` and `Formula` gives the text back. `mashup/language.rs` reads the grammar of M to tell the two
  apart, and to find what a renamed query is called in the formulas of the others.
- Names count capital letters. Only a point and a quotation mark are not allowed in them.
- Excel shows no queries at all when the element `Package` of `Config/Package.xml` stands in a namespace, or when the
  metadata of a query has no entries (`FillEnabled`, `QueryID` and the like).
- Excel writes the item in UTF-16. A workbook whose queries nobody changed keeps the item byte for byte. After a change
  the sealed privacy settings no longer fit the package, and Excel asks for them anew.

### 10zv. Sheets that go to another open workbook (26 Dec 2026)

`Copy` and `Move` take a sheet of another open workbook as Before or After (`automation/sheets_between.rs`). The workbook
of the anchor makes the copy: formulas that read other sheets become links to the workbook they came from, styles are added
to the target's own, and a table keeps its name where that is free. After a move, what read the sheet reads it in its new
workbook. A copy to a new workbook links to the workbook of the sheets left behind in the same way. Refused by name: a sheet
with a PivotTable, and a move out of a macro-enabled workbook (dc-2g5fn).

Excel 16.0.20729 answered 26 December (`calc-host-vba/tests/fixtures/sheets-between-books/`; `known.txt` has what differs):

- Every workbook name that reads the copied sheet comes along, used or not, with the names these use. A name that the target
  has with another meaning stays; the copied sheet then has the source's meaning as a name of its own.
- Sheets copied together read each other in the target. The first of them becomes active.
- Moving the last sheet closes its workbook in Excel; here it is refused.
- A new chart sheet never stands behind the last sheet, and its number counts the chart sheets there are.
- Excel shows a table of another workbook as `Book!Table[Column]`; here the formula has its cells.

### 10zw. Connections with databases and pages (26 Dec 2026)

`WorkbookConnection.OLEDBConnection` and `ODBCConnection`, `Connections.Add` and `Add2`, query tables of databases and web
pages, and the query of a table (`ListObject.QueryTable`, `SourceType`, `Unlink`): `automation/query_tables/connections.rs`.
Settings are read, set and saved. Nothing here opens a database or a page, so `Refresh` is refused by name. Excel 16.0.20729's
answers: `calc-host-vba/tests/fixtures/connections/`. What one would not guess:

- `Connections` lists by name, whatever the order in the file. `Add2` takes only `OLEDB;` and `ODBC;` (error 5 otherwise).
- `EnableRefresh` is False, and cannot be set, for a connection that no query of the workbook uses.
- `Connection =` with the other kind's text changes the kind, and an object of the old kind is gone. A password is dropped
  unless `SavePassword` is on.
- A query of a database or a page that never brought anything is not saved, nor the connection made for it.
- `Ranges` leaves out tables. A table's query has no `Name` and no `FieldNames`.
- With `ServerCredentialsMethod = 3` Excel writes `credentials="prompt"` and then refuses its own file. It is refused here.
- When a connection is deleted, the table that its query filled stays as a plain table.

### 10zx. Filters and sorting by color, icon and date (26 Dec 2026)

`Range.AutoFilter` with every `XlAutoFilterOperator`, `Filter.Operator`, `Count` and `Criteria1`, and `SortField.SortOnValue`,
`SetIcon` and `DataOption`: `automation/autofilter.rs`, `table_facts.rs`, `sort_object.rs`. Excel 16.0.20729's answers:
`calc-host-vba/tests/fixtures/filter-sort/`; `known.txt` there lists what still differs. What one would not guess:

- Black that somebody chose is a font color of its own. The automatic color, which filter 13 keeps, is what a cell has
  before anybody colors it, the text color of the theme included. A sort by font color without a color looks for black.
- `Criteria1` is an `Interior` for a fill, a plain number for a font color, and Empty for "no icon". A filter for no fill
  answers operator 12, and one for the automatic font color 13.
- After a filter by dates (`Criteria2:=Array(2, "3/15/2025")`) `Operator` is 0 and both criteria are errors. True dates
  are taken as well as texts. `Array("=")` as `Criteria1` lets the blank cells through too.
- `-1` as a color is white. A refused filter says "AutoFilter method of Range class failed".
- `SetIcon` works only on a key that sorts by icon.
- Which texts count as numbers when sorting follows the region, so two of the answers differ from ours.

### 10zy. Small members, and cells as web pages (26 Dec 2026)

`automation/small_members.rs`, `more_members.rs` and `web_publishing.rs`; the page is written by
`calc-page-export/src/web_page.rs`, so publishing works in `dnacalc` and the desktop app, not in a browser.
Mail macros publish a range, read the page back and put it in a message. Its `div` carries
`align=center x:publishsource=`, which those macros replace.

- `MemoryFree`, `MemoryUsed` and `MemoryTotal` are type mismatches in Excel, and so here.
- `PublishObjects.Add` looks for the sheet, the cells and the folder at once. `PublishObjects(1)` counts sheets before
  cells, whatever was added first. The parent of an item is the workbook.
- `Goto` without a range goes back to what was selected before the last `Goto`, when that one's range is still selected.
- Without an input method for Asian languages Excel passes over `Validation.IMEMode`. Here it is kept and saved.
- `RangeFromPoint` gave the cell under a shape that the same macro had just added. Here it gives the shape.
- `Workbooks.Add(1)` makes a workbook of one sheet. Copy, Paste and Paste Special by macro keep merged cells.

### 10zz. Table styles, ranges that people may change, and the texts about a table (26 Dec 2026)

`automation/table_styles.rs` and `sheet_edit_ranges.rs`; `ListObject.Comment`, `AlternativeText` and `Summary` are in
`table_facts.rs`, held as `TableWords`. All of it is saved and read back.

- A style made by a macro holds differential formats. `Interior`, `Font` and `Borders` of its elements go through the same
  code as those of conditional formats (`formatting/conditions.rs`, `with_part_format`).
- The formats of a built-in style come from the tables that draw it (`built_in_element` in calc-doc).
- Styles of one's own for slicers and timelines are refused by name.
- A range that people may change goes by its title. The Windows users who need no password are kept from the file and
  not told.
- `DisplayFormat` tells what the style of a table or PivotTable gives a cell too, below the cell's own format
  (`shown.rs`). Its borders are still the cell's own.
- `AutoCorrect.AddReplacement` waits: DNA Calc corrects no words while a person types, so a list would do nothing.

Excel 16.0.20729 answered 156 questions about these (`calc-host-vba/tests/fixtures/table-styles`; `known.txt` lists the five
answers that still differ). What one would not guess:

- There are 170 built-in styles: those of tables, PivotTables, slicers and timelines, in that order. The workbook's own follow.
- A new style is offered nowhere until the macro says so, but tables can have it. The name of a built-in style may be taken.
- A part without a format has an `Interior` to read (all Null), but no `Font`, `Borders` or `StripeSize` (error 438).
- A color alone sets no pattern: `Interior.Pattern` stays Null. Bold and italic are always set together.
- Tables of a style that is deleted take the workbook's default style. An unknown default style is none.
- `Duplicate` without a name fails with "Out of memory".
- `AllowEditRanges.Add` takes the address of a range of any sheet, for its own sheet.
- Values pasted on a merged cell must have its size.

### 10zza. Ends of connectors, points of freeform shapes and checkboxes in cells (26 Dec 2026)

`automation/freeforms.rs` and `small_objects.rs`; 120 questions in `fixtures/connectors`, `known.txt` lists what differs.

- `ConnectorFormat.Type` changes the preset, `RerouteConnections` takes the two sites nearest to each other. Of a shape it is
  for all connectors that join it.
- `ShapeNodes.SetPosition`, `Insert` and `Delete` rewrite the path of a freeform with one path (`ShapeChange::Reshape`). Points
  are read as the shape is turned, and set as if it were not. The box of a changed shape reaches as far as its curves, that
  of a new one as far as their handles. A curve goes with any of its three points. Two points always stay.
- When one end of a connector is free and the shape at the other end is moved by a macro, Excel moves the whole connector.
  Ours stretches it.
- `Range.CellControl.SetCheckbox` works on a protected sheet, `RemoveControls` does not. A checkbox has no `Range.Text`.

### 10zzb. The kind of a shape, the standard column width and macros of opened workbooks (27 Dec 2026)

- `Shape.AutoShapeType` and that of a `ShapeRange` can be set (`ShapeChange::Preset`). The shape loses its adjustments, and a
  freeform becomes the preset. A connector stays one. A name that Excel gave ("Rectangle 1") goes along. The questions are in `fixtures/shape-kinds`.
- `Worksheet.StandardWidth` can be set, not where protection holds the columns.
- `Application.AutomationSecurity` at 3: what a macro opens then runs no macros of its own, though the person can still allow
  them. At 1 and 2 the person's own choice counts, as before: no value lets more run than that.

### 10zzc. Separators, dates from 1904, recent files, watches and custom views (27 Dec 2026)

Excel's answers are in `fixtures/separators`, `fixtures/project-references` and `fixtures/small-areas` of calc-host-vba.

- **Separators** (runtime/separators.rs). `DecimalSeparator` and `ThousandsSeparator` count once `UseSystemSeparators` is
  False. Every open workbook, and one opened later, then calculates, reads entries and shows numbers with them. `CStr`, `Format`
  and `Val` keep the region's. An empty text changes nothing, and the first character counts.
- **`FormulaLocal`** has the separators in use and English function names. `SaveAs` as CSV writes the region's form only with
  `Local:=True`. `NumberFormat` gives built-in dates, times and currencies as the United States write them.
- **`Workbook.Date1904`** recalculates nothing: cells keep their values and show as other dates. It empties Undo and sets
  `Saved` to False. In such a workbook a negative time shows with its sign, and a date before 1904 can't be put (1004).
  `WorksheetFunction` counts dates as the active workbook does.
- **`Application.RecentFiles`** lists what macros put there with `Add` or `AddToMru:=True`. The person's own list is not
  told to a macro.
- **`Application.Watches`** (watch_list.rs) counts from 0, which `Descriptor::first_item` tells enumerations. `Add` takes one cell. Text is
  read on the sheet of the active workbook that was made first. A watched cell that is cut takes its watch along.
- **`Workbook.CustomViews`** (calc-doc and calc-host custom_views.rs). A name that is there is replaced and goes last. With a table in
  the workbook, `Add` and `Show` give 1004. Hidden rows and columns, filtered cells, print area and titles are hidden names `Z_…_.wvu.Rows` of
  their sheet, so they follow the cells. `Show` stops at the first protected sheet that has a filter in the view. Row
  heights are not kept. A binary save refuses changed views.
- Still different: Excel lists a hidden `_FilterDatabase` name for a sheet with an AutoFilter, and where the sheets are not in the
  order they were made in, it leaves the active sheet alone when a view is shown.

### 10zzd. Find in notes, error bars, source data and chart shadows by macro (27 Dec 2026)

Excel's answers are in `fixtures/find-error-bars` and `fixtures/chart-shadows` of calc-host-vba.

- **`Range.Find`** looks in notes and in threaded comments with their replies. Over several areas it goes from area to area, and a cell
  in two areas is found only in the first. An unknown `LookIn` gives error 9, `After` outside the range error 13.
- **`Series.ErrorBar` with `xlCustom`** takes ranges, references in A1 or R1C1, arrays and numbers. No amount, or one that can't be read, gives
  1004; an amount for the other side alone gives 13. Every call returns Empty. Excel takes a Range given straight to the member and gives
  error 13 for one handed on in a Variant; both are accepted here.
- **`Chart.SetSourceData`** by macro: a series keeps the look its row or column had, and a new one starts without a look
  (`chart_design::plotted` with `follow`). A person's change keeps looks by position. A chart from a file keeps the
  direction of its series when `PlotBy` is left out. An empty cell as source takes every series away, and the file then
  holds a plot without series.
- **Shadows** (automation/chart_shadows.rs): `Format.Shadow` of each part of a chart, with its `ForeColor`, and the older
  `Shadow`. Unlike a shape's, `Visible = False` changes nothing, `Visible = True` puts the usual place, blur and size back and keeps the
  color, `ObjectThemeColor` is kept as the RGB color it shows now, and `Obscured` is always mixed. `Shadow = False` takes the shadow away.
- **`Series.LeaderLines`** has `Border`, `Format` and `Delete`. `HasLeaderLines` answers True while the series has no labels. A medium
  `Border` is two points wide and its dashes are long.
- `Series.Values`, `XValues` and error bars take `Range.Value` of one row or one column.
- Still different: Excel brings back the look of a series that was taken away earlier, reads the names of a scatter chart
  by rows as counts, and leaves `HasTitle` False when a scatter chart goes from several series to one.

### 10zze. Lines and bars of a chart group, labels of an axis by macro (27 Dec 2026)

Excel's 103 answers are in `fixtures/chart-lines` of calc-host-vba; all are equal.

- **`ChartGroup.DropLines`, `HiLoLines`, `UpBars` and `DownBars`** are objects with `Name`, `Border`, `Format`, `Select` and `Delete`, the
  bars with `Interior` too (`ChartElement::Group`). Unstated lines are black, up bars nearly white (F9F9F9) and down bars dark (3F3F3F).
  A `Border` color states no width, a medium `Border` is two points wide and its dashes are long. A line taken away by `xlNone` keeps its
  width, and comes back black and solid. A fill hidden by `Format.Fill.Visible = False` keeps its color.
  Lines that are taken away and put back look as at first.
- **`TickLabels.Offset`, `Alignment`, `MultiLevel`** of a category axis are held in `ChartAxis::settings` and saved. A value axis has an `Offset` too,
  which no file keeps; reading the other two there gives error 440.
- **Names in several levels**: a chart whose category range has several columns or rows reads and saves every level. A scatter chart with
  several columns of X values is still refused.
- **`Trendline.ClearFormats`, `ErrorBars.ClearFormats`** return Empty. A trendline added to a chart that a macro made states no look.

### 10zzf. Letters of legend entries, small members of charts, windows and cells (27 Dec 2026)

Excel 16.0.20729 answered the 174 questions of `fixtures/chart-texts` on 27 December; `known.txt` has the lines that still differ.

- **`LegendEntry.Font` and `Format`**: each entry's letters are in `c:legendEntry/c:txPr`, saved and drawn. `Left`, `Top`, `Width` and
  `Height` of an entry and of its key come from the drawing, so they need a page or an installed drawing of charts.
  A font set on the whole legend reaches the entries that have one of their own too. The automatic color of an entry stays automatic (`tx1`).
- **`Interior.ColorIndex` and `Pattern`** of a chart's parts: `Pattern = xlNone` hides the color and keeps it (`Color` −2, `Pattern` still 1),
  `ColorIndex = xlNone` takes it away, and after color 56 the palette begins again. Not taken over: the interior of a series of lines, which
  Excel reads without ever showing it, and the automatic color of one point of a series that has a color of its own.
- **`ChartArea.ClearFormats`** clears the chart area alone, `ChartArea.Clear` everything (what it leaves in Excel is not known). The others answer Empty.
- **`Window.DisplayRightToLeft`** is kept and saved, but sheets are still drawn from left to right.
- **`Range.AutoComplete`, `PageSetup.PrintNotes`, `Pane.PointsToScreenPixelsX/Y`, `Window.ScrollIntoView`, `Shape.Vertices`.** `Vertices` is an array of
  Single, for VBA and for COM clients: any result whose values are all Single is one.

### 10zzg. Labels that show the text of cells (27 Dec 2026)

Excel 16.0.20729 answered the questions of `fixtures/chart-labels` on 27 December. Its labels keep the old text of a cell until the chart is
drawn again; ours follow at once, and these lines are in `known.txt`. The form of the file follows [MS-ODRAWXML].

- **The cells** of a series' labels are `ChartSeries.label_cells` (`c15:datalabelsRange`), a source of the chart like its values: they follow
  inserted rows, renamed sheets and copies. `ChartLabels.cells` says whether labels show them (`c15:showDataLabelsRange`). A label shows
  the text as its cell shows it, before the series' name, the category and the value. An empty cell leaves an empty place, a cell beyond the range none. `ChartLabels` also has `legend_key` and `bubble_size`.
- **`TextRange2.InsertChartField`** of all labels with `msoChartFieldRange` and a formula sets the cells, and with another field changes
  nothing. A text that names no cells is taken and leaves none. Of one label it adds a field (`a:fld`) to the label's own text, where the first one
  takes the place of what the label showed. A field that the chart has nothing for shows its name, `[PERCENTAGE]`. The model keeps fields as `[VALUE]` and the like, with their places in
  `ChartLabels.fields`. A field counts as one letter for `Position`. A shape's text refuses it.
- **`HorizontalAlignment`, `VerticalAlignment` and `ReadingOrder`** of labels and titles are read, set and saved. `VerticalAlignment` takes any number and stays centered.
- **Between the parts** stands a comma, and a new line where a slice shows its name and its share without its value (`ChartLabels::between`).
- **`DataLabels` of a series whose labels show nothing** still takes settings, and a setting that shows something brings the labels back (Excel).
- **A data table** added by a macro to a chart of the older look has no letters or lines of its own (Excel: 10 points, black, gray lines).
- Excel's 6,889 answers of 26 December about the parts of all kinds of charts (`fixtures/chart-parts`) were compared again: 5,650 are equal
  without a drawing of charts. Most others need the drawing or concern settings of kinds that `ChartType` still refuses (pie of pie, surface).

### 10zzh. Pies with a second plot, surfaces and pillars of other shapes (27 Dec 2026)

Excel 16.0.20729 answered the 743 questions of `fixtures/chart-kinds` on 27 December; `known.txt` has the few lines that still differ.

- **`ChartType`** makes and names pie of pie (68), bar of pie (71), the four surfaces (83 to 86) and cylinders, cones and pyramids (92 to 112).
  Bubbles in space (87) and stock charts with volumes (90, 91) are still refused. `space.rs` of calc-doc writes the first ones from a flat chart.
- **A pie with a second plot** is drawn as two pies, or a pie and a column, with the lines between them. `ChartView`'s `second` says which
  slices stand there, by `ChartGroup.SplitType` and `SplitValue`. `Point.SecondaryPlot` moves one, which makes the split a custom one
  (`custSplit`). Without a setting a third of the points, rounded up, stands there. A new `SplitType`
  begins with the points that stand there now, with values below 1 or with shares below 10 percent. `Points` counts "Other" as one more.
- **Where the slices stand** follows from Excel's 24 answers for sizes and gaps (`a_pie_and_its_second_plot_stand_as_in_excel` in calc-chart-render):
  with the radius r, the gap is `GapWidth` percent of r between two pies and half of that before a column, whose width is `SecondPlotSize` percent of r.
  The height of the area limits the first pie only. ASSUMED: how a column of more than 100% shares the height with the pie, known for 150% alone.
- **A surface seen from above** is drawn as a flat grid. Cylinders, cones and pyramids are kept and saved, but drawn as the other pillars are.

### 10zzi. Controls on a sheet: their cells and what else the sheet knows (27 Dec 2026)

`OLEObject.LinkedCell`, `ListFillRange`, `PrintObject` and `AutoLoad` can be read and set, and a save writes them
(`controlPr` in the worksheet). `Placement` is read from the file; another placement than the file's is refused.
The same members, `TopLeftCell`, `BottomRightCell`, `BringToFront`, `SendToBack` and `Activate` are also members of the
control itself (`CheckBox1.LinkedCell`), as in Excel: CalcForms asks the sheet for them (`SheetMember` in its
`SheetControls.vba`). On a UserForm the same call gives error 438.

- A linked cell follows inserted and deleted rows and columns at once, also in the middle of a macro. The controls are
  told where their cells are before they read or write one (`WorkbookEvents::build_controls`), else a CheckBox whose cell
  just moved away writes False into the empty cell that is there now.
- A reference written without `$` moves as the same cell would, not as a relative reference in a name.
- Excel's answers (124, 27 December 2026): `=h2` is kept as H2 and `'Data'!A1` as Data!A1. What names no cells, R1C1 text,
  a leading blank and, for a list, several areas leave the control without cells, and no error says so. A command button,
  label, image or frame has neither member and answers error 440, as does the list of a control other than a combo box or
  list box. When the row of the cell is deleted, `LinkedCell` is `#REF!`. `OLEObjects.PrintObject` can be set but not
  read. A placement other than 1 to 3 is error 1004.
- `OLEObjects("Flag").Object.LinkedCell` is error 438 in Excel, since `Object` is the control without the sheet's
  members. Here it still answers.
- Not there: another placement, and `TopLeftCell` after code moved the control (it answers for the place in the file).

### 10zzj. A part of a shape's text (27 Dec 2026)

`TextRange2.Characters`, `Paragraphs`, `Runs` and `Item` give a part of a shape's text, as does the older
`TextFrame.Characters(Start, Length)`. A part has its own `Font`, `ParagraphFormat` and `Text`; `InsertAfter`,
`InsertBefore`, `Delete` and `TrimText` change it (`automation/shape_text.rs`).

- The model keeps a text as runs for each paragraph (`ShapeBody::runs`), with what each states beside its typeface, size and
  color in `RunLook`, and what a paragraph states in `ParagraphLook`. Runs that look alike are joined.
- A font set for the whole text changes that one setting in every run; before, all runs became alike.
- A typeface of the theme (`+mn-lt`) stays one in the file.
- A save writes a changed part from the run that stood there in the file, so that what the model doesn't keep (the
  language) stays. A text with line breaks, fields or effects of letters in it (`ShapeBody::other_parts`) has one font
  for a macro: a part of it is refused.
- Raised and lowered letters are drawn at two thirds of their size, small capitals at 80%. A double or wavy underline is
  drawn as a single line.
- Not there: `Lines`, `Words`, `Sentences`, `Find`, `Replace`, `ChangeCase`, bullets, tab stops, `BoundLeft` and its like.
- Excel's answers (217, 27 December 2026; `tests/fixtures/shape-text`, two differ): a part whose letters differ answers -2 for
  bold and italic, -2147483648 for a color and the kerning, "" for a typeface, and the first letter's value for the rest. The
  older `Font` answers False, the first size and "Regular". `Paragraphs(1).Text` has the line's end, which is CR; a line
  feed stays inside a paragraph, but the older frame makes a CR of it. The older `Characters(3)` runs to the end of the text.
  An index of zero or past the end is an error; -1 is taken as left out.
- `IndentLevel` moves `LeftIndent` by 36 points for each level, and a new `LineRuleWithin` and its like set the distance to 0.

### 10zzk. Filters of real workbooks, whole worksheets and deleted controls (27 Dec 2026)

Found by running the macros of public workbooks.

- A filter remembers the order its list was sorted in (`AutoFilter::sorted`, the `sortState` within `autoFilter`), the
  arrows that `VisibleDropDown:=False` hides (`hiddenButton`) and the headers merged with the one before (`showButton`).
  Such a filter could not be changed before; about a quarter of the sheet filters in a set of public workbooks are so. A
  sort by color, by an own list or with case still leaves the filter as the file has it.
- A filter may begin over merged cells: a merged cell has its value in its first row, its other rows are blank.
- `SubField` of `Range.AutoFilter` is refused.
- `Cells.Copy` takes the columns under no cell as columns, with their formats, so that columns formatted up to the sheet's
  edge don't make the copy too large. The heights of rows go with a whole worksheet too.
- `Delete` of an ActiveX control (`Shape`, `OLEObject`) takes it out of the worksheet, the drawings and the package. An
  embedded object is still refused. A binary workbook with a deleted control is saved as .xlsx or .xlsm only.
- `Name.RefersToRange` of a workbook's name is that name's range also while the active worksheet has a name of the same
  text, and a worksheet's name answers from its own worksheet.
- `CommandBars.ExecuteMso` asks the page that shows the workbook for the ribbon's command (`ViewRequest::RunOfficeCommand`).
  It runs in turn with the keys of `SendKeys`, once the macro has ended or asks something, for the 427 controls that the
  ribbon's profile gives a command. Guarded macros run none but `MinimizeRibbon`. Without a page it is not available.
  `GetLabelMso` gives the caption from Microsoft's published list. What Excel answers is in 10zzn.
- `Worksheet.CircleInvalid` and `ClearCircles` go the same way, for the worksheet that is shown.
- `Worksheet.Protect UserInterfaceOnly:=True` on a protected sheet without a password sets the protection anew: no file keeps
  that setting, so `Workbook_Open` procedures do this to every sheet.
- `Window.ScrollRow = 1` with frozen rows goes to the first row after them, and `ScrollColumn` likewise.
- `Workbook.RefreshAll` with PivotTables and no connection refreshes each pivot cache.
- `Series.Values` and `XValues` take a list as text (`={1,2.5}`, `={"a","b"}`) or one number, as recorded macros write.
- A sort over merged cells of several sizes fails with Excel's sentence from Microsoft's support page.
- `TextFrame2.HorizontalAnchor` (`anchorCtr`) puts the lines of a text together in the middle, each aligned within their
  width.
- Excel's answers to these are in 10zzn.

### 10zzl. New controls on a sheet, copying them, several areas (dc-m2mm5)

- `OLEObjects.Add` by a macro takes the eleven classes of the Forms library that CalcForms draws on a sheet
  (`Forms.CheckBox.1`, in any case; without `.1` Excel inserts nothing), at any macro level. A file, an icon and every other class are
  refused. For an add-in the member still makes the control of its own (`SheetControlHost`).
- The workbook keeps the control in `ActiveXChanges::added` (calc-doc) and its place as a drawing object with
  `kept = "ActiveX control"`; its name is the drawing object's. The running control is made in the project that holds the
  sheet's module (`CalcFormsHostAddControl`). A sheet that the macro has just made or copied has no module in the running
  project: its controls run in a module of their own (`CalcFormsNewSheets`) until the macro has ended.
- The macro uses the control at once through `OLEObject.Object`. The sheet's module gets a variable and events for it when
  the macros start anew, which they do once the macro has ended; variables of modules lose their values then.
- A save writes the ActiveX part with the control's state, the `controls` of the worksheet and the shape in the legacy
  drawing, but no picture: Excel draws the control when it runs. A binary workbook with a new control is saved as .xlsx or
  .xlsm only.
- A sheet that holds Forms buttons or ActiveX controls is copied with them. The copy of an ActiveX control has the state that
  the running control has at that moment, its own parts in the file and an identifier in a block of 1,024 of the new sheet,
  as Excel numbers them. The code of the sheet is copied as before, so its event procedures belong to the new controls.
- `Hidden`, `ColumnWidth`, `RowHeight` and `AutoFit` work on each area of a range with several.
- Without a place a control stands at the active cell, in its class's own size, on whole pixels (Excel 16.0.20729). Its other
  first properties differ from Excel's in places still, such as the font, which Excel takes from the workbook's.

### 10zzm. Gaps that public macro workbooks showed (dc-3zb90)

- The macros behind buttons of 635 public workbooks ran at the guarded level; each point below stopped at least one of them.
- `Range.Find` and `Range.Text` work in a worksheet function. Find takes its candidates from the cells the workbook holds and
  reads each one, so the formula depends on them; `Text` is item 53 of `GET.CELL`. A search for a format stays refused there.
- Text that enters a formula through `Range.Value` is calculated at once in manual calculation, as a typed one is. A formula
  able to return an array stays refused by `Range.Value`.
- An array larger than its one area is cut, a smaller one leaves `#N/A`, and one dimension goes along each row.
- `Range.Value` knows the class of cells with the system's date and time formats, conditional sections, era letters and
  `General` among other text: the first section decides, whatever its condition, and an era letter alone is no date.
- `Name.RefersToRange` evaluates a name of several areas or with a formula; a constant gives error 1004.
- Value 0 of a list or drop-down control is no choice; a number above its items gives the control's own error 1004.
- `Application.StatusBar` takes True, numbers and Empty.
- Rows or columns that hold the first cell of a conditional format can be deleted, by a person too: the formulas become those
  of the first cell that stays, as those of data validation do.
- Whole rows and columns inserted with `xlFormatFromRightOrBelow` take the formats, not the sizes, of what follows them.
- Validation rules in a file's extension list, such as a list on another sheet, follow shifted, sorted, copied and
  cleared cells, and can be changed. A rule whose settings changed is written among the sheet's own rules.

### 10zzn. Excel's answers on filters, sheets, rows and ribbon commands (27 Dec 2026)

Excel 16.0.20729 under en-ZA. The questions and answers are fixtures of calc-host-vba: filters-and-sheets, rows-and-columns
and ribbon-commands. What still differs is in each `known.txt`.

- `Rows` and `Columns` stay rows and columns through `Item`, `Rows("2:3")`, `Offset`, `Resize`, `EntireRow` and
  `DataBodyRange.Rows`: `Count` and `For Each` go by them. `Cells`, `Areas(n)`, `Selection`, a name, `Union` and `Intersect`
  give cells. `Range(a.Rows(1), a.Rows(3))` counts rows. `Rows.Item(1, 2)` is error 1004. Of several areas `Count` has those of
  the first and `For Each` those of all. The same goes for `For Each` of add-ins and outside programs.
- `For Each` makes the cells of a range one at a time, so a loop over a whole column that ends early is quick.
- One formula given to a whole range by `Value` is relative to the first cell, as with `Formula`. Formulas by `Value` enter
  with implicit intersection.
- An array of one row repeats down its range, one of one column across; what is beyond a larger one is `#N/A`.
- `Protect UserInterfaceOnly:=True` on a protected sheet without a password applies all its arguments anew.
- `Shape.Visible` takes any positive number and -1 as true, and refuses other negative ones.
- A whole worksheet copied takes sizes, outline levels and the standard width along, and can be pasted only from A1.
- `VisibleDropDown:=False` without a field is error 1004. A hidden arrow stays hidden until the field gets a condition without it.
- `CommandBars.ExecuteMso`: names go by their case. Bold, italic, wrapping, alignment, copy, cut, the ways of pasting,
  gridlines, headings and calculation are done when it returns. Other commands go to the page as before. Tabs and groups give
  error 5, pasting with nothing copied fails. These commands use other members, so a Guarded macro may run them.
- `GetPressedMso` of what is no toggle is error 5. `Undo` and `Redo` are off in a macro.
- `CommandBars("Ribbon")` is found by its name only. Its height is 178, 78 folded and 21 hidden; `Width` is always 1424 here.
  DNA Calc doesn't know whether a person folded the ribbon before the macro: `MinimizeRibbon` sets the page's ribbon to what
  the macro has made of it. `HideRibbon` and `SHOW.TOOLBAR` hide it for the macro only.
- A series may take several ranges in brackets, `=(Data!R2C1:R3C1,Data!R5C1:R6C1)`.
- Not done: `GetImageMso`.

### 10zzo. Loops over ranges, repeated array formulas and controls through their shapes (dc-3zb90)

Excel's answers of 27 December 2026 (16.0.20729) are the fixture `several-areas` of `calc-host-vba`; its `known.txt` has what
still differs, which is `CallByName` with an empty name.

- `For Each` over a range asks at each step how far the range reaches now: rows that the loop deletes shorten it, inserted ones
  lengthen it, and it ends quietly when the whole range is gone.
- An array of formulas given to a larger range repeats, and a formula that stands again is relative to the first cell it stood in.
- A `Change` handler that writes its own cell without end stops in Excel after 45 calls with error 28, "Out of stack space".
  DNA Calc stops after 48, the same count that `Application.Run` has. Excel's own number depends on its stack.
- `Shape.Left`, `Top`, `Width`, `Height` and `Visible` of an ActiveX control are those of the running control, as through its
  `OLEObject`. The shape gives Singles and `msoTrue`.
- `Range.Find`, `Replace` and `AutoFilter` read the cell that is given to them as what to look for.
- `NumberFormat = 0` sets the format "0".
- `BuiltinDocumentProperties` also has "Content type", "Content status", "Language" and "Document version". Only the status can
  be set. Excel hasn't been asked yet how it counts these four.
- `dnacalc run --click` presses an ActiveX control in its middle, so all of its mouse events run, not only `Click`.
- Excel keeps a validation or formatting rule that asks for another sheet in the worksheet's extension list. Such a rule
  follows that sheet's new name and its removal in the saved file too, so it no longer stands in the way of `Name`,
  `Delete` and `Copy`. A sparkline and a rule with parts that are only kept still do.
- A bare macro name behind a button means the workbook's own procedure, also when it is called `Load` like one that the
  forms bring along.
- `Range.Value` reads formats such as `_ * #,##0_ ;_ * \-#,##0_ ;_ @_ `, which end in a space or have a currency sign after a
  backslash. They give a number, no currency.
- `Workbook.LinkSources` for DDE and OLE links gives Empty in a workbook that has none.
- `CheckBoxes(Array("a", "b"))`, and the same for the other old collections and `DrawingObjects`, gives these objects as one, by
  name or number. A name that isn't there fails the whole call. Excel hasn't been asked yet what class it gives.
- A Forms control follows its cells as the file's `moveWithCells` and `sizeWithCells` say, on the screen, in print and for
  `Top` and `Height`, when rows are inserted, deleted or sized. `Shape.Placement` reads and sets it. A new control moves with
  its cells and keeps its size (`xlMove`), as the files of Excel say.
- `horizontalDpi` and `verticalDpi` may be 0 in a page setup, as in one workbook of six.
- Excel 2007 says only in the sheet's legacy drawing where an ActiveX control or an embedded object stands, what it looks
  like, whether it prints and which cells go with it. Such controls work and are saved there. `AutoLoad` has no place in
  that file, and a save that would need it is refused.
- A copy down to the last row of the sheet takes the cells that are used. Rows that are only hidden or of another height
  don't count for it.
- `Top`, `Left`, `Height` and `TopLeftCell` of a shape, picture or control of the file go by its cells once rows or columns
  were inserted, deleted or sized, and also where the file's own transform names another place than its cells. Still open:
  the `Top` of a running ActiveX control after rows went in above it, and the place that is saved of one that code moved
  before they did.

### 10zzp. Shapes beside controls and whole rows (dc-3zb90, dc-m2mm5)

Excel hasn't been asked about these yet, except where it is said.

- A worksheet without a module in the file gets an empty one when the project adds controls or the sheet has ActiveX controls.
- `Range("A1") = OLEObjects(1).Object` stores the control's value: an object of the project gives its default member.
- `Left`, `Top`, `Width`, `Height` and `Visible` of several shapes at once also work with an ActiveX control among them.
- `LockAspectRatio` of a Forms control is `o:lock aspectratio` in the legacy drawing; when it is on, the other side goes along.
  That of an ActiveX control's shape is still refused, and so is `ScaleWidth`.
- `ZOrder` leaves controls and embedded documents alone that stand only in the legacy drawing.
- A new Forms button can be saved on a sheet that has ActiveX controls of the file.
- Copied whole rows are written to the last column that any worksheet uses. Past it each row has one format, so rows pasted on
  hundreds of rows no longer count as millions of cells.
- An empty `dataConsolidate` element in the file doesn't stop a copy of the worksheet.
- A built-in cell style is found by its English name and by the name the file gives it (`Styles("Normal")` where the file says
  "Standard"). `Name` answers the English one, and the file keeps its own when it is saved.
- `ActiveWindow.SelectedSheets.HPageBreaks` and `VPageBreaks` are those of the active sheet; on any other `Sheets` they are error 450.
- `True` where a number is wanted is -1, and a number where a Boolean is wanted counts as `True` unless it is 0
  (`Selection.Subtotal ... SummaryBelowData:=True` of the macro recorder, `Close 0`, `Protect , 1, 1`).
- `Font.OutlineFont` and `Font.Shadow` of a shape's text or a button take `False`, as the macro recorder writes them. `True` is refused.
- `Activate` of a hidden sheet does nothing and gives no error. `Select` of one is error 1004.
- A worksheet takes up to 65,536 conditional rules and as many validation rules.
- `IconCriterion.Icon` chooses an icon for one threshold, `xlIconNoCellIcon` for none. The other thresholds keep the icons they
  show, and `ReverseOrder` is `False` from then on. A new `IconSet` puts its own icons back. Files keep such a rule in the
  worksheet's extension list (`custom="1"` and `x14:cfIcon`); it is shown, filtered by, saved and copied with its sheet.

## 11. Open items

- Value date/currency conversion is measured in section 9 but not implemented in this profile yet.
- Unequal array/area shapes, overlapping conforming array puts, table intersections, fractional Range
  indices, multi-area Offset/Resize and Names.Item IndexLocal/RefersTo forms remain typed refusals
  owned by dc-1nbp.6. E11's 1×3 array produced different 2×2 layouts in the first and second areas.
  Reversed-order, transposed-source and mixed-area probes are needed to identify the placement rule.
- Value/Value2 text assignment accepts ordinary text. Formula-like strings, numeric/date/boolean/error
  spellings, apostrophe conversions, empty strings and undecodable UTF-16 refuse pending E11; the
  entry parser detects these ambiguous forms but does not supply invented Automation coercions.
- The COM translator records typed E11 refusals for unsupported SAFEARRAY ranks and element types
  before member dispatch. The supported form remains a 2-D SAFEARRAY(VARIANT); a Windows control
  checks that Value2 puts of other legal forms cannot bypass refusal recording.
- Command writes use the desktop's mutable session callback (`with_session_mut`, wired in dc-km7i); event
  writes use the observer's and VBA event host's scoped session loan.
- Session WorksheetFunction calls supply numeric mode, environment and reference reads; unavailable
  catalogue services (for example SUBTOTAL exclusion facts) remain typed refusals.
- Review findings of 2026-11-14, repaired by lane om-e with regression controls: one recursive
  result/event cleanup releases every acquisition not owned by a wrapper; borrowed client objects
  release at call end; Invoke positional arguments occupy slots 0..k-1; EXCEPINFO sets wCode=0 and
  scode; typed results QueryInterface for the declared IID; only the projection records refusals;
  the desktop ApplicationHost shares the session's EnableEvents switch; AutomationSecurity get is
  values-only; foreign parameter types and layout verification callers come from the descriptor.
  Native Windows regression execution remains for the coordinator; Linux tests cover argument
  binding, refusal recording and values-only AutomationSecurity.
- One handler per descriptor member (no second name switch inside a handler) remains open, as
  directed by the owner for lane om-d's work.
- x86 builds: not supported (DNA Calc ships x64).
