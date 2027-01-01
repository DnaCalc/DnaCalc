# What the packages for Linux and the Mac share. A script that reads this has set `root` and stands in it.

# The full path of a file or folder that is there. (`realpath -e`, which a Mac's own realpath does not know.)
existing() {
  [ -e "$1" ] || { echo "ERROR: $1 is not there" >&2; return 1; }
  realpath "$1"
}

# Shortens the builder's own folders in what the compiler makes from here on, in the build folder $1: a program and its page
# name their source files in their error messages. `cargo xtask` has the same in tools/xtask/src/cargo.rs.
shorten_paths() {
  export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$(rustc --print sysroot)=rust --remap-path-prefix=$root=dnacalc --remap-path-prefix=$1=build"
}

# Fails when a file in $@, or in a folder of it, names a folder of the builder: what shorten_paths should have left out.
no_builders_folders() {
  local folder found
  for folder in "$HOME" "$root"; do
    found=$(LC_ALL=C grep -rlF "$folder/" "$@" || true)
    [ -z "$found" ] || { echo "ERROR: these name $folder:" "$found" >&2; return 1; }
  done
}

# The page's block for the executables, built into $1 unless DNACALC_CALC_PAGE names one that is there already.
page_block() {
  if [ -n "${DNACALC_CALC_PAGE:-}" ]; then
    existing "$DNACALC_CALC_PAGE"
    return
  fi
  cargo xtask app bundle classic-preview --out "$1/page" --pack "$1/calc-page.block" >&2 || return
  no_builders_folders "$1/page" || return
  existing "$1/calc-page.block"
}

# The notices the repository keeps for ported code, then the crate licences of what the executable of package $1
# links (names, versions, SPDX expressions from cargo metadata) for target $2, with cargo's further arguments after.
notices() {
  local package=$1 target=$2
  shift 2
  cat deploy/notices/ported.txt
  printf '\n==============================================================================\n'
  printf 'Crates linked into %s (name, version, licence expression, from cargo metadata)\n' "$package"
  printf '==============================================================================\n\n'
  cargo metadata --locked --format-version 1 --filter-platform "$target" "$@" |
    jq -r '[.packages[] | select(.source != null) | "\(.name) \(.version)\t\(.license // "see the crate")"] | unique[]'
  printf '\nThe full licence texts of these crates are not yet included (dc-ysl.2).\n'
}

# Packs the folder $2 of $1 as $3: sorted names, fixed owner and time (the commit's), so that it is reproducible.
tarball() {
  tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="$(git show -s --format=%cI HEAD)" -C "$1" \
    -cf - "$2" | gzip -9n > "$3"
}

# The folder with Excel-DNA's own files, which Windows add-ins need when Windows compatibility is on
# (docs/architecture/WINDOWS_COMPATIBILITY.md). It fails when they are not there: every package has them. Call it before
# the long build.
excel_dna_files() {
  local from=${DNACALC_EXCEL_DNA:-${LINUX_ADDINS:-$HOME/work/linux-addins}/exceldna-build/excel-dna}
  if [ ! -f "$from/ExcelDna.Host.Linux.so" ]; then
    echo "ERROR: no Excel-DNA files in $from. Make them with: migration/linux-addins.sh build exceldna" >&2
    return 1
  fi
  existing "$from"
}
