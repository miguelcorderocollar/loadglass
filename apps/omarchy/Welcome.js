.pragma library

// The first-run welcome's numbers (WelcomeSheet.qml), from one snapshot
// only: what is in use (inactive copies left out, like the owner tabs), the
// clients installed on this machine, and the always-loaded tokens of the
// active skills. `records` are InventoryModel records, `clientIds` its
// availableClientIds map, `label` its clientLabel.
function stats(records, clientIds, snapshot, label) {
  var result = { agents: [], skills: 0, mcps: 0, plugins: 0, issues: 0, tokens: 0, partial: false }
  var list = records || []
  for (var i = 0; i < list.length; i++) {
    var record = list[i]
    if (record.kind === "diagnostic") { result.issues++; continue }
    if (record.owner === "inactive") continue
    if (record.kind === "skill") {
      result.skills++
      if (record.alwaysOnTokens >= 0) result.tokens += record.alwaysOnTokens
    } else if (record.kind === "mcp") result.mcps++
    else if (record.kind === "plugin") result.plugins++
  }
  var agents = Object.keys(clientIds || {})
  agents.sort(function(left, right) { return String(label(left)).localeCompare(String(label(right))) })
  result.agents = agents
  result.partial = !!(snapshot && snapshot.scan && snapshot.scan.status === "partial")
  return result
}
