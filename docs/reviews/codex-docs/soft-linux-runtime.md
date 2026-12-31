# The soft_x87 downloads leave out a Linux requirement shared by Python, C and .NET

**Confusion when choosing a deployment system.** Linux x64, soft_x87 v0.1.0 at `9957926f22b47f46ed875f8cb815a85d557acf7f`. This is a documentation gap identified from the binaries. I did not run an older Linux installation.

1. In a fresh directory unpack `soft_x87-0.1.0-linux-x64.tar.gz`. Read “Get it” in its README. It lists Linux x64, Python 3.9 or later and .NET 8 or later, then says “The library has no dependencies.”
2. Install the matching release wheel into an empty local folder with `pip install --no-index --no-deps --target pkg soft_x87-0.1.0-py3-none-linux_x86_64.whl`. Extract the .NET library with `unzip soft_x87.0.1.0.nupkg runtimes/linux-x64/native/libsoft_x87.so`.
3. Run `sha256sum pkg/soft_x87/libsoft_x87.so soft_x87-0.1.0-linux-x64/lib/libsoft_x87.so runtimes/linux-x64/native/libsoft_x87.so`.
4. Run `readelf -d pkg/soft_x87/libsoft_x87.so | grep NEEDED` and `readelf -Ws pkg/soft_x87/libsoft_x87.so | grep GLIBC_2.34`.

**Observed** — All three shared libraries are identical. They require libgcc_s.so.1, libc.so.6 and the Linux x64 loader. The symbols pthread_key_create, pthread_key_delete and pthread_setspecific require GLIBC_2.34. The wheel's platform tag is just linux_x86_64. On glibc 2.43 the example returned 4.8022161381804285 as advertised.

**Expected** — Distinguish language packages from native runtime requirements. A reader choosing a machine needs to know that the shipped Linux x64 shared library needs glibc 2.34 symbols and libgcc_s. A machine meeting the language and processor versions alone may lack those. I did not check the static library or other architectures for this requirement.

**Reproduction** — 2/2 independent extractions and installs. All three archives passed SHA256SUMS each time.
