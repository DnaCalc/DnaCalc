#!/usr/bin/env python3
# dc-vengg: xlOil-COM's Application/Workbook/Worksheet/Window/Range classes are COM-backed (ATL, Excel type
# library). Off Windows every method of them is NotAvailableHere. Rather than hand-write ~70 signatures,
# each symbol the Python module needs from them is defined here as a stub that throws, naming the symbol.
# usage: gen_unavailable.py <file of mangled symbol names> > unavailable.S
import sys
names = [l.strip() for l in open(sys.argv[1]) if l.strip()]
print('\t.text')
for i, n in enumerate(names):
    print(f'\t.globl {n}\n\t.type {n},@function\n{n}:\n\tleaq .Lname{i}(%rip), %rdi\n\tjmp xloilNotAvailable@PLT\n\t.size {n},.-{n}')
print('\t.section .rodata')
for i, n in enumerate(names):
    print(f'.Lname{i}:\n\t.string "{n}"')
print('\t.section .note.GNU-stack,"",@progbits')
