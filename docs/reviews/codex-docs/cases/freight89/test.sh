set -eu
mkdir -p previous release
cp FirstAddIn.xll 'FirstAddIn (1).xll'
cp FirstAddIn.xll firstaddin.xll
cp FirstAddIn.xll previous/FirstAddIn.xll
cp FirstAddIn.xll release/FirstAddIn-2.xll
for name in 'FirstAddIn (1).xll' firstaddin.xll previous/FirstAddIn.xll release/FirstAddIn-2.xll; do
    cmp FirstAddIn.xll "$name"
done
args=(--macro-level unguarded --json)
dnacalc recalc loads.xlsx --out ready.xlsx --addin FirstAddIn.xll "${args[@]}" >ready.json 2>ready.err
for item in normal copy lower folder version; do
    case "$item" in
        normal) file=FirstAddIn.xll ;;
        copy) file='FirstAddIn (1).xll' ;;
        lower) file=firstaddin.xll ;;
        folder) file=previous/FirstAddIn.xll ;;
        version) file=release/FirstAddIn-2.xll ;;
    esac
    opts=(--addin "$file" "${args[@]}")
    dnacalc recalc ready.xlsx --out "$item.xlsx" "${opts[@]}" >"$item-recalc.json" 2>"$item-recalc.err"
    dnacalc get "$item.xlsx" C2 C3 B6 B7 "${opts[@]}" >"$item-get.json" 2>"$item-get.err"
    dnacalc diff "$item.xlsx" "${opts[@]}" >"$item-diff.json" 2>"$item-diff.err"
    dnacalc print "$item.xlsx" --out "$item.pdf" "${opts[@]}" >"$item-print.json" 2>"$item-print.err"
    dnacalc print "$item.xlsx" --out "$item.png" "${opts[@]}" >"$item-png.json" 2>"$item-png.err"
    dnacalc set ready.xlsx C2 '=INDEX(SHARES(B2:B3),1,1)*B5' --out "direct-$item.xlsx" "${opts[@]}" >"$item-direct.json" 2>"$item-direct.err"
done
dnacalc recalc copy.xlsx --out restored.xlsx --addin FirstAddIn.xll "${args[@]}" >restored.json 2>restored.err
dnacalc diff copy.xlsx --addin FirstAddIn.xll "${args[@]}" >against.json 2>against.err || test $? = 1
