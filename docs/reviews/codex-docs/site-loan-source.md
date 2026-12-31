# The website’s first C command needs a missing loan.c, and the one in the download fails to link

**Dead end at compilation.** Public [library walkthrough](https://dnacalc.com/libraries/#c) on 29 December 2026, site build `742bcbf990a13006419b098bec3eeff7401392e2`. Same order in `docs/site/developers/libraries.md` at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`. Linux x64 `libraries-v0.3.1` at `acc14436c7841b54be57c6c4e8afca6860dace9e`, GCC 15.2.

1. Start with just the C tarball in a new directory. Run the website’s C section in order.

```sh
tar xzf dnacalc-libraries-0.3.1-linux-x64.tar.gz
export PKG_CONFIG_PATH=$PWD/dnacalc-libraries-0.3.1-linux-x64/lib/pkgconfig
export LD_LIBRARY_PATH=$PWD/dnacalc-libraries-0.3.1-linux-x64/lib
cc loan.c $(pkg-config --cflags --libs dnacalc_functions) -o loan && ./loan
```

2. Look for loan.c in the extracted tree. Copy the one in its examples directory to the current directory and repeat the compiler command.
3. In a separate trial save the C block that comes **after** the shell commands on the page as loan.c. Repeat the same command.

**Observed** — Step 1 gives `loan.c: No such file or directory`. Step 2 fails to link, including undefined references to dna_answer and dna_define. Only step 3 prints the promised 2289.67.

**Expected** — Before the build, explain that the reader needs to save the following short PMT program in the current directory as loan.c. The download’s identically named program does more and needs the full dnacalc library, as shown in `docs/guide/libraries/c.md`.

**Reproduction** — 2/2 separate extractions, including both failures and the successful control.
