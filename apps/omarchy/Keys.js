.pragma library

// Every key binding of the inventory, in one table. The key handler
// (InventorySurface.qml), the footer key row and the shortcuts list all read
// it, so the list can never drift from what the keys do.
//
//   id     the action the handler runs (InventorySurface.runAction)
//   group  browse | filter | act | window: the shortcuts list's sections
//   keys   the footer legend, never translated
//   legend every key that does it, for the shortcuts list (defaults to keys)
//   label  i18n key of the short footer label ("" when not in the footer);
//   describe  i18n key of the line in the shortcuts list
//   typed  the characters that trigger it; arrows, Enter, Esc and Tab
//          arrive as PanelKeyCatcher signals instead and have none
var bindings = [
  { id: "open", group: "act", keys: "↵", label: "hint.open", describe: "keys.do.open", typed: ["e", "E"], legend: "↵  e" },
  { id: "move", group: "browse", keys: "↑↓", label: "hint.move", describe: "keys.do.move", typed: [], legend: "↑  ↓" },
  { id: "moveDown", group: "browse", keys: "j", label: "", describe: "keys.do.moveDown", typed: ["j"] },
  { id: "moveUp", group: "browse", keys: "k", label: "", describe: "keys.do.moveUp", typed: ["k"] },
  { id: "search", group: "browse", keys: "/", label: "hint.search", describe: "keys.do.search", typed: ["/"] },
  { id: "kind", group: "browse", keys: "←→", label: "hint.kind", describe: "keys.do.kind", typed: ["f", "F"], legend: "←  →  Tab  f" },
  { id: "expand", group: "browse", keys: "→←", label: "", describe: "keys.do.expandPlugin", typed: [], legend: "→  ←  ↵" },
  { id: "read", group: "act", keys: "space", label: "hint.read", describe: "keys.do.read", typed: [], legend: "Space" },
  { id: "prevFile", group: "act", keys: "[", label: "hint.prevFile", describe: "keys.do.prevFile", typed: ["["] },
  { id: "nextFile", group: "act", keys: "]", label: "hint.nextFile", describe: "keys.do.nextFile", typed: ["]"] },
  { id: "source", group: "act", keys: "m", label: "hint.source", describe: "keys.do.source", typed: ["m", "M"] },
  { id: "owner", group: "filter", keys: "o", label: "hint.owner", describe: "keys.do.owner", typed: ["o", "O", "i", "I"], legend: "o  i" },
  { id: "client", group: "filter", keys: "c", label: "", describe: "keys.do.client", typed: ["c"] },
  { id: "scope", group: "filter", keys: "s", label: "", describe: "keys.do.scope", typed: ["s"] },
  { id: "clearFilters", group: "filter", keys: "x", label: "", describe: "keys.do.clearFilters", typed: ["x", "X"], legend: "x  Del" },
  { id: "menu", group: "act", keys: ".", label: "hint.actions", describe: "keys.do.menu", typed: ["."] },
  { id: "copy", group: "act", keys: "y", label: "hint.copy", describe: "keys.do.copy", typed: ["y", "Y"] },
  { id: "terminal", group: "act", keys: "t", label: "hint.terminal", describe: "keys.do.terminal", typed: ["t", "T"] },
  { id: "plugin", group: "act", keys: "p", label: "hint.plugin", describe: "keys.do.plugin", typed: ["p", "P"] },
  { id: "add", group: "act", keys: "a", label: "hint.add", describe: "keys.do.add", typed: ["a", "A"] },
  { id: "rescan", group: "window", keys: "r", label: "hint.rescan", describe: "keys.do.rescan", typed: ["r", "R"] },
  { id: "settings", group: "window", keys: ",", label: "hint.settings", describe: "keys.do.settings", typed: [","] },
  { id: "shortcuts", group: "window", keys: "?", label: "hint.shortcuts", describe: "keys.do.shortcuts", typed: ["?"] },
  { id: "clear", group: "window", keys: "esc", label: "", describe: "keys.do.clear", typed: [], legend: "Esc" }
]

var groups = ["browse", "filter", "act", "window"]
var groupLabels = { browse: "keys.group.browse", filter: "keys.group.filter", act: "keys.group.act", window: "keys.group.window" }

function byId(id) {
  for (var i = 0; i < bindings.length; i++) if (bindings[i].id === id) return bindings[i]
  return null
}

// The action a typed character runs, or "".
function actionFor(text) {
  for (var i = 0; i < bindings.length; i++)
    if (bindings[i].typed.indexOf(text) >= 0) return bindings[i].id
  return ""
}

function inGroup(group) {
  return bindings.filter(function(binding) { return binding.group === group })
}
