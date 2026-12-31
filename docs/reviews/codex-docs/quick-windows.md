# The Linux quick check fails because it requires a Windows library it skips building

**Dead end for a Linux developer checking a fresh checkout.** Commit `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, x86-64 Linux, Rust 1.94.1, .NET SDK 10.0.116.

1. Start with a fresh copy of that revision, no target directory and an empty NuGet package cache. I used a local working copy from the commit, four build jobs, cached Rust crates and no outside package feeds.
2. Follow “Build and check” in `docs/guide/libraries/README.md`. Choose `cargo xtask libraries --quick` because the guide says it leaves Windows and JavaScript out.
3. Check `echo $?` and the final results. List the native files with `unzip -Z1 target/libraries/packages/DnaCalc.0.3.1.nupkg | grep /native/`.

**Observed** — The C, Python and C# examples passed. The command nevertheless exited 1, with this sole failure.

```text
LIBRARIES FAILED  C# published for 64-bit Windows
dnacalc_native.dll is missing
```

The locally generated package contains only `runtimes/linux-x64/native/libdnacalc_native.so`. The task publishes the Mortgage example locally for win-x64 and requires the Windows DLL. PowerShell and JavaScript were separately marked “not run”. The published GitHub package of the same version includes Windows DLLs for x64 and x86.

**Expected** — The documented Linux quick check should be able to succeed without Windows artifacts. A check requiring a deliberately omitted platform should be skipped. A person following this guide needs to know that a successful Linux build currently leaves the overall command red with .NET installed.

**Reproduction** — 2/2 clean builds, different working directories, fresh targets and package caches. The native builds alone took 415 and 453 seconds here. No Windows execution was needed to observe the failure.
