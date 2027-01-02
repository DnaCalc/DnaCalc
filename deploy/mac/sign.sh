#!/usr/bin/env bash
# Signs "DNA Calc.app" with the owner's Developer ID, has Apple check it (notarization), and packs it for people. The owner's
# step, never an agent's. It needs no Mac: rcodesign does it on Windows (Git Bash), Linux and a Mac.
#
#   deploy/mac/sign.sh "DNA Calc.app" OUT.zip API_KEY.json [what rcodesign needs to find the certificate]
#
# The certificate, for example: --p12-file developer-id.p12   (it asks for the password)
#   or, when the key is in Windows' own store: --windows-store-name user --windows-store-sha1-fingerprint <fingerprint>
# API_KEY.json comes from: rcodesign encode-app-store-connect-api-key -o API_KEY.json ISSUER KEY_ID AuthKey_KEY_ID.p8
# With "none" in its place nothing is sent to Apple: a trial of the signature alone.
#
# rcodesign 0.29.0: https://github.com/indygreg/apple-platform-rs/releases
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
app=$1 out=$2 key=$3
shift 3
[ $# -gt 0 ] || { echo "say where the certificate is, for example --p12-file developer-id.p12" >&2; exit 2; }
[ -x "$app/Contents/MacOS/dna-calc-desktop" ] || { echo "$app is no DNA Calc.app" >&2; exit 2; }
case $out in *.zip) ;; *) echo "$out: the packed program is a .zip" >&2; exit 2;; esac
runtime=(--code-signature-flags runtime)
# This checks beforehand what Apple is going to refuse, and needs the owner's real certificate.
[ "$key" = none ] || runtime+=(--for-notarization)
rcodesign sign "$@" "${runtime[@]}" --entitlements-xml-file "$here/entitlements.plist" "$app"
[ "$key" = none ] || rcodesign notary-submit --api-key-file "$key" --staple "$app"
rm -f "$out"
# Keeps the program's right to run, which a plain copy on Windows loses.
python3 -I - "$app" "$out" <<'P'
import os, sys, zipfile
app, out = sys.argv[1].rstrip("/"), sys.argv[2]
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as packed:
    for folder, _, files in sorted(os.walk(app)):
        for name in sorted(files):
            path = os.path.join(folder, name)
            entry = zipfile.ZipInfo(os.path.relpath(path, os.path.dirname(app) or ".").replace(os.sep, "/"))
            entry.create_system, entry.compress_type = 3, zipfile.ZIP_DEFLATED
            entry.external_attr = (0o100755 if "/Contents/MacOS/" in "/" + entry.filename else 0o100644) << 16
            with open(path, "rb") as content:
                packed.writestr(entry, content.read())
P
echo "$out"
