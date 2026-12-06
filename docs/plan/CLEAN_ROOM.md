# How we learn Excel: the clean-room rules

Owner, 2026-12-01. These rules apply to every agent and every repository in the project (DnaCalc,
CalcVBA, the Handbook, the evidence repositories) and to every lane brief. `AGENTS.md` carries
the short form. `docs/plan/RESEARCH_SOURCES.md` adds the source tiers for function algorithms.

## What we do

We re-implement Excel's **public interface**: the formula language and its functions, the COM
object model, the C API for add-ins, VBA, Office.js, the file formats and the application as a
user sees it. We learn it by using Excel through those same public interfaces and recording what
it does. That is clean-room reverse engineering of the interface. We do not study Excel's internal
implementation, even where it is exposed as DLLs with exports that could be discovered but are not
documented.

## Allowed

1. **Running Excel normally**, under `tools/excel-session/on-private-desktop.ps1` or Touchstone,
   with inputs we generate or corpus files under their triage rules, and recording its answers.
   Recorded answers are facts; we may publish them (owner, 2026-10-31).
2. **Calling Excel and Office only through documented public interfaces:**
   - the COM object model, including reading its type libraries through the documented COM APIs,
     as every COM client and the VBE's Object Browser do; hidden type-library members only where
     Microsoft documents them;
   - the C API as the Excel XLL SDK documents it (`xlcall.h`, `Excel12v`, the `xl...` functions);
   - Office.js, VBA source code run in the VBE, and the user interface as a user drives it;
   - the file formats as Microsoft's published Open Specifications describe them.
3. **Observing from our own side of an interface.** An add-in, XLL, COM event sink or VBA module
   that we wrote may log what Excel passes to it and what Excel returns to its calls, including
   the documented structures handed across (XLOPER12, VARIANT, SAFEARRAY, BSTR, DISPPARAMS).
4. **Documented Windows and C runtime functions** that Microsoft Learn documents, called by their
   documented names (for example `LCMapStringEx`, `VarR8FromI4`, `SysStringLen`, `exp`).
5. Public documentation, specifications, papers and textbooks, and the code tiers 1 to 3 in
   `RESEARCH_SOURCES.md`.

## Not allowed, whoever asks

These are tier 4. Nobody does them, a brief never asks for them, and a lane that finds one in a
plan or a note strikes it and tells the coordinator.

1. **Microsoft source code**, including leaked NT or CRT source.
2. **Reading Microsoft machine code:** disassembly, decompilation, or any other reading of the
   instructions of Excel, Office, VBA (VBE7) or Microsoft runtime libraries.
3. **Debuggers and instrumentation of Excel or Office processes:** attaching a debugger,
   breakpoints, single-stepping, code injection, hooking or detouring, API monitors and tracers,
   reading or dumping process memory (beyond the structures passed to our own code across a
   documented interface). This is as strictly forbidden as disassembly.
4. **Undocumented entry points:** enumerating Excel's or Office's DLLs and calling their exports,
   ordinals or COM interfaces that Microsoft does not document, even when they can be found. For
   example `Declare ... Lib "VBE7" Alias "VarPtr"` is out.
5. **Looking inside the installation:** binaries, resources, string tables, templates, help files,
   fonts and bundled data, other than opening a documented-format file Excel writes for a user.
6. **Remembered internals:** an agent's recollection of how Excel works inside (internal function
   names, structures, algorithms said to be Excel's) is not a source. Every fact cites a public
   document or a recorded observation.
7. **Changing Excel:** Trust Center, macro security, File Block, its registrations or its files.

## Microsoft's text and assets

- Function names, argument names and object-model names are the interface; we use them.
- We do not ship Microsoft's text, icons, artwork, templates or fonts in the products. The apps
  show our own function descriptions and link to Microsoft's article for each function.
- The Handbook quotes Microsoft's English one-line function descriptions as attributed quotations
  (copyright Microsoft, with the article's URL, outside the CC BY licence). Nothing else of
  Microsoft's text is reproduced.
- Openly licensed material Microsoft publishes under an open licence (for example the Selawik font,
  OFL) is used under that licence like any other.

## Work done under the earlier wording

The earlier tier 4 forbade source, disassembly and decompilation but did not name debuggers or
undocumented exports. Three things fall under the rules above and are being undone:

- The X0 boundary tracer (`crates/calc-xll-reference/native/trace.cpp`, 2026-11-01 to 11-11)
  attached a debugger to Excel. It is removed; `run.ps1` now runs only without it. Facts that rest
  only on traced captures are re-established from our own side of the interface (dc-w0wyr).
- A suggested debugger step for BETAINV (dc-j9k.676) was struck before it ran.
- `CalcVBA/conformance/excel-measurements/variant-layout.vba` declares an undocumented VBE7 export;
  it is replaced (dc-y9xxo).

## Processors: the x87 atlas (owner, 2026-12-06)

The same discipline holds when the subject is a processor. The x87 atlas
(`docs/x87-atlas/README.md`) characterises Intel's and AMD's x87 instructions through their public
interface, the instruction set: what an instruction returns for its inputs. We infer an algorithm's
shape and fit its constants from those results, as we do for Excel's functions.

Allowed:

1. **Running instructions normally** from our own user-mode programs (inline assembly, our probe
   harness) with inputs we generate, and recording what we see from our side: results, status and
   control words, exceptions. Recorded results are facts; we may publish them.
2. **Identifying the processor** through CPUID and what the operating system reports to user mode
   (family, model, stepping, the microcode revision), to key the evidence.
3. **The vendors' public documentation:** the Intel 64 and IA-32 Software Developer's Manuals, the
   AMD64 Architecture Programmer's Manual, optimisation guides, published errata and
   specification updates, and published measurements of x87 accuracy made from outside the chip.
   Patents are public but describe designs, not a given product: a patent is a hypothesis to test,
   never a statement of what a processor does.

Not allowed, whoever asks:

1. **Reading inside the processor:** extracting, dumping, decrypting or disassembling microcode or
   microcode updates; debug and unlock modes (JTAG, DCI and the like); undocumented model-specific
   registers or internal buses used to read arrays, tables or constants; fault injection or
   glitching.
2. **Other people's insides:** dumps, decrypted microcode, or reverse-engineered internal tables and
   algorithms of a vendor's floating-point unit, even when they are published.
3. **Side channels** (timing, power, cache or electromagnetic) used to learn internal tables or
   constants.
4. **Other people's work goes through the source tiers, after a provenance check.** Emulators and
   projects that model vendor transcendentals (Bochs and its SoftFloat layer, 86Box, Blink, z86,
   github.com/xsleonard/x87-transcendental and the like) are sources under
   [RESEARCH_SOURCES.md](RESEARCH_SOURCES.md): permissive code is tier 2, LGPL or GPL code is tier 3
   (an analyst reads it and only facts leave; implementers never open it). Before anything is used,
   the analyst establishes how the source learned what it encodes. Derived from public manuals or
   from running the processor (black-box fitting): its facts may cross. Derived from microcode
   dumps, die photos, unlock modes or other insides: nothing crosses, as item 2 says.
5. **Remembered internals:** as for Excel, an agent's recollection of how a vendor's x87 works inside
   is not a source; every fact cites a public document or a recorded result.
6. **Changing the processor:** loading our own microcode, writing model-specific registers, changing
   firmware settings. Hosts keep the microcode their vendor and operating system supply, and each
   run records its revision.

## When in doubt

Leave it out and ask the coordinator. A fact we cannot learn through the public interface is a fact
we do without.
