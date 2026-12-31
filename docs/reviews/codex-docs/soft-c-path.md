# The soft_x87 C example cannot find its header after unpacking the Linux download

**Dead end at compilation.** soft_x87 v0.1.0, commit `9957926f22b47f46ed875f8cb815a85d557acf7f`, Linux x64, GCC 15.2.

1. In a new directory unpack `soft_x87-0.1.0-linux-x64.tar.gz` from the release. Its checksum matches SHA256SUMS.
2. Follow the README’s “Complete examples” entry for C. Put the tag’s `gists/c/exp_x87.c` in this directory.
3. Run the command at the top of the file, `cc exp_x87.c -Isoft_x87/include soft_x87/lib/libsoft_x87.a -lm -o exp_x87 && ./exp_x87`.

**Observed** — GCC stops at line 9 with `fatal error: soft_x87.h: No such file or directory`. The archive creates `soft_x87-0.1.0-linux-x64/`. Neither of the two paths starting with `soft_x87/` exists.

**Expected** — The stated unpack-and-compile sequence should run the comparison. Tell readers to use the extracted versioned directory for both paths, or rename it before compiling. Using the actual directory gave the Intel and AMD columns, starting at 2.7182818284590451 for x = 1.

**Reproduction** — 2/2 independent extractions and builds.
