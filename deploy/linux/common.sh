# What the packages for Linux share. A script that reads this has set `root` and stands in it.

# The page's block for the executables, built into $1 unless DNACALC_CALC_PAGE names one that is there already.
page_block() {
  if [ -n "${DNACALC_CALC_PAGE:-}" ]; then
    realpath -e "$DNACALC_CALC_PAGE"
    return
  fi
  cargo xtask app bundle classic-preview --out "$1/page" --pack "$1/calc-page.block" >&2 || return
  realpath -e "$1/calc-page.block"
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

# excel_dna <folder>: Excel-DNA's own files, for Windows add-ins with Windows compatibility on (docs/architecture/
# WINDOWS_COMPATIBILITY.md). `migration/linux-addins.sh build exceldna` makes them. A package without them says so when
# someone loads such an add-in.
excel_dna() {
  local from=${DNACALC_EXCEL_DNA:-${LINUX_ADDINS:-$HOME/work/linux-addins}/exceldna-build/excel-dna}
  if [ -f "$from/ExcelDna.Host.Linux.so" ]; then
    install -D -m 0644 -t "$1" "$from"/*
  else
    echo "WARNING: no Excel-DNA files in $from: this package cannot run Windows add-ins" >&2
  fi
}
