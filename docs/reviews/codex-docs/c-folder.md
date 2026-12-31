# The first C example cannot find its header when the download folder has a space

**Dead end at installation.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. The archive's `guide/c.md` and `docs/guide/libraries/c.md` at `0354694cb47f90a30077b521e7c3ef08512fc721` give the same commands. Bash 5.3.9, pkg-config 2.5.1, GCC 15.2.0.

1. Make an empty folder called `My Programs`. Put the release's `dnacalc-libraries-0.3.1-linux-x64.tar.gz` there. In Bash, start in that folder.
2. Run the guide's first block exactly.

   ```sh
   tar xzf dnacalc-libraries-*-linux-x64.tar.gz
   cd dnacalc-libraries-*-linux-x64/
   export PKG_CONFIG_PATH=$PWD/lib/pkgconfig LD_LIBRARY_PATH=$PWD/lib
   cc examples/loan.c $(pkg-config --cflags --libs dnacalc) -o loan && ./loan
   ```

3. Check that `include/dnacalc.h` exists. Run `pkg-config --cflags --libs dnacalc` alone. For comparison run `cc examples/loan.c -Iinclude -Llib -ldnacalc -o loan && ./loan` in the same unpacked directory.

**Observed** — The guide's compile exits 1 with `examples/loan.c:3:10: fatal error: dnacalc.h: No such file or directory`. Both paths printed by pkg-config contain a backslash before the space. Bash splits the command substitution there. The direct relative paths work, print payments 2289.67 and 2666.07 and save loan.xlsx.

**Expected** — The first example should build with the supplied header and library. Explain up front that the printed Bash command needs a path without spaces all the way to the unpacked directory, or tell readers how to use the relative include and library directories.

**Reproduction** — 2/2 clean, checksum-verified extractions in `My Programs` and `DNA Tools 1`. The relative paths worked both times. The printed block also worked earlier under a path without spaces.
