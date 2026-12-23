# Our object model as an ordinary library for VBA: the comparison (dc-dls0z)

The owner's question (2026-12-21): should DNA Calc's object model reach CalcVBA as just another COM library,
and not as a special case?

**Recommendation: yes for the contract, no for the binary form.** Our library should be a type library plus
objects that CalcVBA calls itself, by one route, early and late (form C below). The objects should stay
in-process Rust objects, not `IDispatch` pointers. Most of it exists: what is special today is one file that
answers every call a second time.

## The three forms

**A. Today.** The library part is already ordinary: CalcVBA compiles against type information made from the
descriptor, with Excel's real IIDs, DISPIDs and vtable slots (`calc-vba/src/descriptor.rs`). Every object we
hand out (the model's objects, forms, controls, pages, return values) already implements CalcVBA's object
interface, `HostObjectServices`: early call, late call, enumerate, subscribe, ask for an interface. Only the
typed route uses it. On the general route CalcVBA asks our host instead, and `SpreadsheetHost`
(`calc-vba/src/runtime/spreadsheet.rs`, 32 `ComHal` methods, about 450 lines) finds out which of eight kinds
the object is and calls it, once for early calls and again for late ones. Each object kind has a second pair
of entry points for that.

**B. A binary COM library.** The objects become the `IUnknown`/`IDispatch` wrappers of `calc-com-host`, and
CalcVBA calls them like DAO or ADO.

**C. A library of in-process objects.** The type library as today, the same objects as today, and CalcVBA's
general route calls `HostObjectServices` itself when the object is one of these. `SpreadsheetHost` keeps what
a library has: its classes and its application object.

| | A. today | B. binary COM | C. in-process library |
|---|---|---|---|
| Special handling left in DNA Calc | Which-kind-is-it dispatch, twice; a second entry pair per kind | None in the call path | None in the call path |
| Special handling left in CalcVBA | Host hooks for calls, enumeration, type names, default values | None | One more route beside vtable, dispatch and portable class; it already has a name in the call record (`HostObject`) |
| Windows | Works | `calc-com-host` has it, early and late | Works |
| Linux, macOS | Works | Linux x64 has late calls (`sysv.rs`); early vtables, events, arrays and foreign arguments are open (dc-931fj, dc-17spk.14). Nothing for macOS or arm64 | Works |
| wasm | Works | Not possible: `calc-com-host` does not build there. A or C has to stay for the browser | Works |
| A call's cost | Finding the kind, then the model | Converting every argument and result to a wire `VARIANT` and back, a SAFEARRAY copy for each `Range.Value` | One pointer comparison, then the model |
| Events and callbacks | The typed route delivers workbook and worksheet events and four Application events; the general route has `WithEvents` on controls only | Connection points, on Windows only | `subscribe_event`, which the objects already have, on both routes |
| A member not built yet | Typed refusal naming the bead that owns it | Only an HRESULT and text cross the wire; the typed refusal needs a side channel | Typed refusal, unchanged |
| Guarded | Does not check our own objects | Would have to tell our wrappers from outside ones | Does not check our own objects; outside objects are checked where they are obtained (dc-i1l9w) |
| Outside callers (Python, C++, an Automation client) | Use `calc-com-host` | The same wrappers | Use `calc-com-host`, unchanged |

The cost row is read from the code, not measured.

## Why not B

It would be the most conventional form, but it cannot be the only one: the browser needs another, so the
special case would stay and we would have two to keep equal. It also turns a call within one process into a
trip through wire values, and loses the typed refusals the corpus work depends on. `calc-com-host` remains
the right form for callers outside VBA.

## Steps to C

All five are done (2026-12-23, dc-dls0z); `docs/architecture/OBJECT_MODEL.md` section 8 says how it works now.

Each is one change with its tests, and A keeps working in between.

1. CalcVBA: on the general route, a call, enumeration, event subscription, type name or default value on a
   `HostObject` goes to its own services when it has them. The host is asked only when it has none. Tests:
   a small library in `calcvba-host`, on VM3 and the JIT, early and late.
2. DNA Calc: move the pin, then delete the kind-by-kind dispatch in `spreadsheet.rs` and the second entry
   pair (`invoke_early_hal`, `invoke_dynamic_hal`, `invoke_hal`), one kind at a time: return values, pages,
   collections, controls, forms, then the model's objects.
3. `WithEvents` on Application, Workbook and Worksheet objects then goes through `subscribe_event` on both
   routes, and the refusal in `advise_events` goes. Application events not built yet stay with dc-p89s2.
4. Measure a member call before and after in a release build (`Range.Value2` on one cell, and on 1,000
   cells), and drop any step that makes it slower.
5. Rewrite OBJECT_MODEL.md section 8's VBA paragraph.

Two special cases remain and are real: a document module (`Sheet1`, `ThisWorkbook`) is a VBA class and one of
our objects at once, and a UserForm is a VBA class with a designer behind it. Office does the same for those.

## For the owner

Agree with C, and step 1 can start in CalcVBA. Nothing a user sees should change, apart from step 3.
