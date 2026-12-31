# Linux readers are told to rebuild Excel-DNA add-ins even when they can try the existing file

**Potential dead end for a reader without source code.** Both `linux-v0.3.0` tarballs at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. Unpack the Linux CLI and desktop archives in a fresh folder. Read the add-in paragraph of README.txt and of share/doc/dna-calc/README.
2. Check the Windows .xll row in `docs/guide/LINUX.md` §4 for a C# add-in made with Excel-DNA.
3. Run `dnacalc --help` and find `--windows-compatibility`. Compare the release notes and “Windows compatibility” in `docs/user/add-ins.md`.

**Observed** — Both packaged introductions rule out Windows XLL and COM add-ins. The Linux guide groups Excel-DNA with native C and directs readers to rebuild from source. The same version’s CLI help and release notes say to try a Windows Excel-DNA XLL with Windows compatibility. The detailed guide calls out .NET 10 and explains which features may fail. It also describes limited support for .NET COM add-ins.

**Expected** — Distinguish the default behavior from the optional compatibility setting at the point readers decide whether to give up or rebuild. Native Windows C/C++ XLLs still need a rebuild. A Windows Excel-DNA file may be tried as supplied.

**Reproduction** — 2/2 independent reads from the archives and fresh CLI help runs. This is a documentation conflict. I did not test a particular Windows binary.
