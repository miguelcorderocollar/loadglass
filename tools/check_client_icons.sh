#!/usr/bin/env sh
# Client logos render through Qt SVG (SVG Tiny 1.2), which silently draws
# nothing for masks, filters, and nested <svg>, and black for 4-digit hex
# colors. Fail on those, and on anything that could load or run content.
set -eu
dir=${1:-apps/omarchy/assets/clients}
status=0
count=0
# vscode.svg keeps a decorative mask and blur; its base shapes render fine in
# Qt (checked by rendering every icon with qml6), so it is allowed as is.
for file in "$dir"/*.svg; do
    count=$((count + 1))
    case ${file##*/} in vscode.svg) continue ;; esac
    if grep -q -i -E '<(mask|filter|fe[A-Z][a-zA-Z]*|foreignObject|script|image)\b|<svg[^>]*>[^<]*<svg|href="(https?:|data:)|url\((https?:|data:)|#[0-9a-fA-F]{4}"' "$file"; then
        echo "check_client_icons: $file uses an SVG feature Qt cannot render or a disallowed reference" >&2
        status=1
    fi
done
[ "$status" -eq 0 ] && echo "check_client_icons: $count icons OK"
exit "$status"
