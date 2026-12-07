#!/bin/sh
# Catches two plugin mistakes qmllint does not: a view calling
# `modelRoot.name` that Panel.qml does not define (a runtime TypeError), and
# a file using a qs.Ui type without importing qs.Ui (the panel fails to load).
set -eu
dir=${1:-apps/omarchy}
status=0
for name in $(grep -ohE "modelRoot\.[A-Za-z_]+" "$dir"/Inventory*.qml "$dir"/*Sheet.qml | sed 's/.*\.//' | sort -u); do
  # Declared here, or a base-Panel property Panel.qml sets at its root
  # (two-space indent, e.g. `  moduleName: "…"`).
  if ! grep -qE "(property [A-Za-z<> ]+ $name\b|function $name\(|alias $name\b|signal $name\b|^  $name:)" "$dir/Panel.qml"; then
    echo "Panel.qml does not define modelRoot.$name" >&2
    status=1
  fi
done
ui_types=$(find "$OMARCHY_PATH/shell/Ui" -name '*.qml' -exec basename {} .qml \; | tr '\n' '|' | sed 's/|$//')
for file in "$dir"/*.qml; do
  if grep -qE "^[[:space:]]*($ui_types)[[:space:]]*\{" "$file" && ! grep -q '^import qs.Ui' "$file"; then
    echo "$file uses a qs.Ui type without importing qs.Ui" >&2
    status=1
  fi
done
[ "$status" -eq 0 ] && echo "omarchy plugin API: ok"
exit "$status"
