#!/bin/sh
# Catches two plugin mistakes qmllint does not: a view calling
# `modelRoot.name` that Panel.qml does not define (a runtime TypeError), and
# a file using a qs.Ui type without importing qs.Ui (the panel fails to load),
# and translation catalogs that drift from the keys the QML uses.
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

# Translations: every catalog key the QML uses exists in i18n/en.json, and
# every other catalog has each used key and is a subset of en.json with the same %N placeholders
# and the same plain/plural shape. A missing key shows the raw key on
# screen; a dropped %1 silently loses a name or a count.
if ! python3 -I - "$dir" <<'PY'
import glob, json, os, re, sys

directory = sys.argv[1]
failures = []
try:
    with open(os.path.join(directory, "i18n", "en.json"), encoding="utf-8") as handle:
        english = json.load(handle)
except (OSError, ValueError) as error:
    print(f"i18n/en.json: {error}", file=sys.stderr)
    sys.exit(1)

namespaces = {key.split(".")[0] for key in english}
CATEGORIES = {"zero", "one", "two", "few", "many", "other"}

def placeholders(text):
    return sorted(set(re.findall(r"%[0-9]", text)))

def forms(value):
    return value.values() if isinstance(value, dict) else [value]

for key, value in english.items():
    if isinstance(value, dict):
        if "other" not in value or not set(value) <= CATEGORIES:
            failures.append(f"en.json: {key} needs CLDR plural forms with 'other'")
    elif not isinstance(value, str) or value == "":
        failures.append(f"en.json: {key} is empty or not a string")

# Keys the QML names: arguments of t/tn/tr/trn, plus any other literal that
# looks like a catalog key (keys passed around before lookup).
used = set()
for path in sorted(glob.glob(os.path.join(directory, "*.qml"))):
    source = open(path, encoding="utf-8").read()
    for match in re.finditer(r'\b(?:t|tn|tr|trn)\("([A-Za-z0-9_.]+)"', source):
        used.add((os.path.basename(path), match.group(1)))
    for match in re.finditer(r'"([a-z0-9]+(?:\.[A-Za-z0-9_]+)+)"', source):
        if match.group(1).split(".")[0] in namespaces:
            used.add((os.path.basename(path), match.group(1)))
for name, key in sorted(used):
    if key not in english:
        failures.append(f"{name}: uses {key}, which i18n/en.json does not define")

for path in sorted(glob.glob(os.path.join(directory, "i18n", "*.json"))):
    name = os.path.basename(path)
    if name == "en.json":
        continue
    try:
        catalog = json.load(open(path, encoding="utf-8"))
    except ValueError as error:
        failures.append(f"{name}: {error}")
        continue
    if not isinstance(catalog, dict):
        failures.append(f"{name}: not a JSON object")
        continue
    # A key the QML uses must be translated everywhere, not left to fall
    # back to English.
    for source, key in sorted(used):
        if key in english and key not in catalog:
            failures.append(f"{name}: {key} (used in {source}) is missing")
    for key, value in catalog.items():
        if key not in english:
            failures.append(f"{name}: {key} is not in en.json")
            continue
        reference = english[key]
        if isinstance(reference, dict) != isinstance(value, dict):
            failures.append(f"{name}: {key} must be {'a plural object' if isinstance(reference, dict) else 'a string'}")
            continue
        if isinstance(value, dict) and ("other" not in value or not set(value) <= CATEGORIES):
            failures.append(f"{name}: {key} needs CLDR plural forms with 'other'")
            continue
        expected = placeholders(reference["other"] if isinstance(reference, dict) else reference)
        for form in forms(value):
            if not isinstance(form, str) or form == "":
                failures.append(f"{name}: {key} has an empty form")
            elif placeholders(form) != expected:
                failures.append(f"{name}: {key} has placeholders {placeholders(form)}, en.json has {expected}")

for failure in failures:
    print(failure, file=sys.stderr)
sys.exit(1 if failures else 0)
PY
then
  status=1
fi

[ "$status" -eq 0 ] && echo "omarchy plugin API and translations: ok"
exit "$status"
