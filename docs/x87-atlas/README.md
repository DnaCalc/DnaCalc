# The x87 atlas: Intel and AMD, every instruction, to the last bit

A CalcFunc side quest, scoped as a numeric emulation project of its own (owner direction
2026-12-06). Goal: characterise every x87 calculation instruction on Intel and on AMD processors
to the last bit, the way the function banks characterise Excel's functions, and build software
models that reproduce each vendor exactly. The result is an asset by itself: a documented,
evidence-backed description of where the two vendors' x87 units differ, a probe corpus anyone can
rerun, and a software x87 that can answer as Intel or as AMD on any platform (wasm, ARM, a pure C
build, or the other vendor's x86).

Epic dc-gj1cr. It shares the smart-fuzzer's method and tooling, and should improve them in turn:
recipes and index addressing for input sets, digests instead of stored readings, diamonds and
their neighbourhoods, lessons that carry a found edge to sibling instructions, platform classes.
Here the oracle is a CPU instead of Excel, so it is fast, local and free to ask.

## The shape of the journey: T

1. **Across (the bar): gather and plan the complete set.** Every x87 instruction that computes a
   value, grouped by whether IEEE 754 and the vendor manuals pin its bits, with the special
   operands (denormals, pseudo-denormals, unnormals, NaN payloads and their selection,
   infinities, zero signs), the control word (precision and rounding control, including whether
   the transcendentals honour them) and the status word (C1 round-up, precision and other flags).
2. **Light longitudinal coverage:** a small fixed probe set per instruction (canaries), run on
   every host and again when a host's CPU or microcode changes, with a digest per instruction and
   host. A new difference anywhere shows up without deep work.
3. **Down (the stem): the four instructions DNA Calc needs, deep first.** F2XM1, FYL2X, FPATAN and
   FPTAN are the ones Excel's code reaches (through its x87 exp, power, atan, atan2 and tan
   chains). For each: dense probing on every host, the differences located, the algorithm's shape
   found, then its constants fitted, until a software model reproduces each vendor bit for bit on
   every probe. FYL2XP1, FSIN, FCOS and FSINCOS follow later.

## The instructions

| Group | Instructions | Expectation | Plan |
|---|---|---|---|
| Exactly specified arithmetic | FADD, FSUB, FSUBR, FMUL, FDIV, FDIVR, FSQRT (and the integer and memory forms) | IEEE 754 fixes the result under each precision and rounding control | light coverage; deep only if a difference appears |
| Exactly specified, x87-specific | FPREM, FPREM1, FRNDINT, FSCALE, FXTRACT, FABS, FCHS, loads, stores, FBLD, FBSTP, FIST/FISTTP, compares | Specified by the manuals | light coverage, with special operands and flags |
| Constants | FLDPI, FLDL2E, FLDL2T, FLDLG2, FLDLN2, FLD1, FLDZ | Fixed 64-bit significands; rounding control may change the last bit | complete (a few values each) |
| Microcoded transcendentals: DNA Calc's four | F2XM1, FYL2X, FPATAN, FPTAN | Not pinned; vendors may differ in the last bits | **deep first** |
| Microcoded transcendentals: the rest | FYL2XP1, FSIN, FCOS, FSINCOS | Not pinned; large-argument reduction differs by design | deep later |
| Behaviour outside the values | special encodings, NaN payload selection, flags, exceptions, precision control on transcendentals | Mostly specified, not all identically by both vendors | light coverage, then the cases that differ |

## The processors we can ask

| Host | CPU | Family / model | Notes |
|---|---|---|---|
| this Windows PC | AMD Ryzen 7 4800H (Zen 2) | 23 / 96 | Excel's machine: the reference for DNA Calc |
| dna-firehorse | AMD EPYC (Zen 1) | 23 / 1 | Linux, KVM |
| kode-fi | AMD EPYC Rome (Zen 2) | 23 / 49 | Linux |
| dna-koderbot | Intel Haswell | 6 / 60 | Linux, KVM |
| xladn | Intel Broadwell-EP (DigitalOcean) | 6 / 79 | Linux |

The four Linux hosts are virtual machines: their CPUID shows the hypervisor's model, so the
physical generation is not established (the first probe, 2026-12-06, gave identical bits on the
two AMD hosts and identical bits on the two Intel hosts). The Ryzen is physical. The light set
x87-canary/2 (862 digest lines, 1,942,114 rows; `hosts/`) on all five, 2026-12-06: the Ryzen
equals both EPYC hosts on every line and in `settle`; the two Intel hosts equal each other; the
two classes differ on 112 lines, all in the eight microcoded transcendentals, never in an exactly
specified instruction. So the AMD Linux hosts answer as Excel's machine does for x87 work.
Rechecked after the runner fix of dc-gj1cr.11: x87-canary/4 records FPTAN and FSINCOS with C2 set
(an operand outside +-2^63) as the one value they leave, where the earlier files hold a stack
underflow of the runner (the same on every host, so it never separated the classes).
dna-firehorse's version-4 file against dna-koderbot's version 3 has the same 886 argument digests
and 136 differing lines: the 112 above and the 24 RD and RU lines of version 3, all in the eight
transcendentals. The Ryzen's version-4 canary and `settle` (microcode 8600106) equal dna-firehorse's
on all 886 lines and all 520 settle lines, and differ from dna-koderbot's version 3 on the same 136
lines; its `deep` and `map` chunks for F2XM1 and FYL2X equal dna-firehorse's (256 + 256 walks,
384 + 576 map chunks). dna-koderbot, kode-fi and xladn rerun under dc-gj1cr.3. A claim names
the CPUID it saw and the host it ran on. More generations, for example
newer cloud instance types, need the owner's yes before any new host is used. Each probe run
records CPUID family, model and stepping and the microcode revision.

## How CalcFunc uses the models (owner, 2026-12-06)

On x86-64 the engine always runs the processor's own instructions: DNA Calc on a machine calculates
the way Excel would on that machine. The software models are optional compatibility modes (answer
as Intel, answer as AMD, or Hybrid), slower than the hardware, and the only route on wasm, ARM or a
pure C build. They are wired into CalcFunc early (dc-gj1cr.9) and improve in place.

## How evidence is kept

As in [the semantics atlas](../semantics/README.md): each finding is a claim with a stable id
(`X87.F2XM1.INTEL-6-60.EDGE-…`: subject, the host class as CPUID shows it, kind), a status
(measured, documented, inferred, open, contradicted) and its evidence. Here the evidence is a probe recipe, the host fingerprint and digests of the 80-bit
results and status words, with the differing inputs kept as rows. Inputs and outputs are 80-bit
values written as hex, so any language can replay them.

The clean-room rules apply here as they do to Excel ([CLEAN_ROOM.md](../plan/CLEAN_ROOM.md),
"Processors"): we read the vendors' public manuals and run instructions from our own programs;
we never read inside the processor (microcode, internal tables, debug modes, side channels) or
use anyone else's dumps.

## The documents

- [INVENTORY.md](INVENTORY.md): every value-computing instruction and form, what the Intel and AMD
  manuals pin, the control word, the status word, the special operands.
- [PLAN.md](PLAN.md): claim ids and evidence, probe recipes per group, the light longitudinal set,
  the deep plan for the four, milestones.
- [CLAIMS.md](CLAIMS.md): what has been measured, per host class.
- [HARNESS.md](HARNESS.md): the probe runner (`tools/x87-atlas`), the recipe form, digests and
  differing rows, and what the smart fuzzer gains.
- `hosts/<host>/`: each host's `canary.tsv` (digests of the longitudinal set) and `settle.txt`.

## Related work

- [x87 in CalcFunc](../design/x87-in-calc-func.md): the `Fpu` trait, the `Hard` and `Soft`
  backends.
- dc-as2q1: the first feasibility probe (Intel against our software x87).
- dc-xado4: which Excel functions reach the four instructions, and what Hard, Soft and Hybrid
  cost.
- [The smart-fuzzer plan](../research/smart-fuzzer-plan.md): the recipe language and digests this
  project reuses.
