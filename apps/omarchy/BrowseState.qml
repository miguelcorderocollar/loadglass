import QtQuick
import Quickshell

// Owns the persisted browse controls shared by popup and window modes.
Item {
  id: root
  visible: false

  property string defaultKindFilter: "skill"
  property string retention: "1 minute"
  property int selectedIndex: 0
  property string decision: "defaults"
  property double decisionAgeMs: -1

  property alias searchText: persisted.searchText
  property alias kindFilter: persisted.kindFilter
  property alias clientFilter: persisted.clientFilter
  property alias scopeFilter: persisted.scopeFilter
  property alias originFilter: persisted.originFilter
  property alias evidenceMode: persisted.evidenceMode

  readonly property string debugText: {
    if (root.decision === "defaults")
      return "Browse state: defaults (no prior activity)"
    var reason = root.decision === "reset" && root.retention === "never"
      ? " (restoration disabled)" : ""
    return "Browse state: " + root.decision + " · last used "
      + formatAge(root.decisionAgeMs) + " ago" + reason
  }

  PersistentProperties {
    id: persisted
    reloadableId: "miguelcorderocollar.skills-mcp-visualizer-browse-state-v3"
    property string searchText: ""
    property string kindFilter: "skill"
    property string clientFilter: ""
    property string scopeFilter: ""
    property string originFilter: ""
    property string evidenceMode: ""
    property double lastActivityAtMs: 0
  }

  readonly property var supportedKindFilters:
    ["skill", "mcp", "plugin", "marketplace", "diagnostic"]
  // Owner filters. Legacy evidence values are migrated in restore().
  readonly property var supportedEvidenceModes:
    ["mine", "plugin", "harness", "distro", "unknown", "inactive", "all"]

  function retentionMs(value) {
    switch (String(value || "").toLowerCase().trim()) {
    case "never": return 0
    case "always": return -1
    case "5 minutes": return 5 * 60 * 1000
    case "15 minutes": return 15 * 60 * 1000
    default: return 60 * 1000
    }
  }

  function formatAge(ageMs) {
    var age = Number(ageMs)
    if (!isFinite(age) || age < 1000) return "less than a second"
    var seconds = Math.floor(age / 1000)
    if (seconds < 60)
      return seconds + (seconds === 1 ? " second" : " seconds")
    var minutes = Math.floor(seconds / 60)
    if (minutes < 60)
      return minutes + (minutes === 1 ? " minute" : " minutes")
    var hours = Math.floor(minutes / 60)
    return hours + (hours === 1 ? " hour" : " hours")
  }

  function reset() {
    root.searchText = ""
    root.kindFilter = root.defaultKindFilter
    root.clientFilter = ""
    root.scopeFilter = ""
    root.originFilter = ""
    root.evidenceMode = ""
    root.selectedIndex = 0
  }

  function touch() {
    persisted.lastActivityAtMs = Date.now()
  }

  function restore() {
    // Older versions persisted an "all" kind sentinel and a binary evidence
    // override. Normalize both before deciding whether the rest of the state
    // is recent enough to retain.
    var normalizedKind = String(root.kindFilter || "").toLowerCase().trim()
    if (root.supportedKindFilters.indexOf(normalizedKind) < 0)
      root.kindFilter = root.defaultKindFilter
    var normalizedEvidence = String(root.evidenceMode || "").toLowerCase().trim()
    if (normalizedEvidence === "user" || normalizedEvidence === "important") normalizedEvidence = "mine"
    else if (normalizedEvidence === "system") normalizedEvidence = "harness"
    else if (normalizedEvidence === "catalog") normalizedEvidence = "inactive"
    if (normalizedEvidence !== "" && root.supportedEvidenceModes.indexOf(normalizedEvidence) < 0)
      root.evidenceMode = ""
    else if (normalizedEvidence !== root.evidenceMode)
      root.evidenceMode = normalizedEvidence
    var nowMs = Date.now()
    var lastActivityMs = Number(persisted.lastActivityAtMs)
    var hasTimestamp = isFinite(lastActivityMs) && lastActivityMs > 0
    if (!hasTimestamp) {
      root.decision = "defaults"
      root.decisionAgeMs = -1
      root.reset()
    } else {
      var ageMs = Math.max(0, nowMs - lastActivityMs)
      var keepMs = root.retentionMs(root.retention)
      root.decisionAgeMs = ageMs
      if (keepMs < 0 || (keepMs > 0 && ageMs < keepMs)) {
        root.decision = "retained"
      } else {
        root.decision = "reset"
        root.reset()
      }
    }
    persisted.lastActivityAtMs = nowMs
  }
}
