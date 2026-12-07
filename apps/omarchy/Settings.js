.pragma library

// Settings live inline on the plugin's bar entry in ~/.config/omarchy/shell.json
// (`bar.layout.<section>[]`). The shell injects them into bar widgets only; a
// panel summoned by a keybinding or launcher, and the service, read the same
// entry through ConfigEntry.qml, which watches the file (the shell's scoped
// `barConfig` copy is only a fallback: it is not refreshed on saves).

var sections = ["left", "centerBegin", "center", "centerEnd", "tray", "right"]

function entryFor(barConfig, moduleName) {
  var layout = barConfig && barConfig.layout ? barConfig.layout : null
  if (!layout) return ({})
  var names = sections.slice()
  for (var extra in layout) if (names.indexOf(extra) < 0) names.push(extra)
  for (var s = 0; s < names.length; s++) {
    var entries = layout[names[s]] || []
    for (var i = 0; i < entries.length; i++) {
      var entry = entries[i]
      if (entry && String(entry.id || "") === moduleName) return entry
    }
  }
  return ({})
}

// The first defined value among the injected settings, the bar entry, and the
// fallback.
function value(settings, entry, name, fallback) {
  var direct = settings ? settings[name] : undefined
  if (direct !== undefined && direct !== null) return direct
  var stored = entry ? entry[name] : undefined
  if (stored !== undefined && stored !== null) return stored
  return fallback
}

// "on", "true", true, and 1 are on; everything else is off. Older configs
// stored notification switches as "on"/"off" strings.
function flag(raw, fallback) {
  if (raw === undefined || raw === null || raw === "") return fallback
  if (raw === true || raw === 1) return true
  var text = String(raw).toLowerCase().trim()
  return text === "on" || text === "true" || text === "1" || text === "yes"
}
