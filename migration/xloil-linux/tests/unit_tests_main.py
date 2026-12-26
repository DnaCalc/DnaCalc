#!/usr/bin/env python3
"""Writes the program that runs xlOil's unit tests: unit_tests_main.py <a file of xlOil/tests> > main.cpp"""
import pathlib
import re
import sys

path = pathlib.Path(sys.argv[1])
text = path.read_text(encoding="utf-8-sig", errors="replace")
# Visual C++ finds the file's own operator for a type of another namespace from inside Assert. The standard's rules don't.
found = "namespace msxll { using ::operator==; }\n" if "operator==(const msxll::" in text else ""
print(f'#include "{path}"\n{found}#include <cstdio>\nint main()\n{{\n  int failed = 0;')
owner = None
for kind, name in re.findall(r"^\s*TEST_(CLASS|METHOD)\((\w+)\)", text, re.M):
    if kind == "CLASS":
        owner = name
    else:
        print(f'  try {{ Tests::{owner} own; own.{name}(); std::puts("ok {owner}.{name}"); }}\n'
              f'  catch (const std::exception& e) {{ ++failed; std::printf("FAILED {owner}.{name}: %s\\n", e.what()); }}')
print("  return failed;\n}")
