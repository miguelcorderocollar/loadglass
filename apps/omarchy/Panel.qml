import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "Settings.js" as SettingsLib
import "Welcome.js" as WelcomeLib

// Thin coordinator for scanner state, settings, actions, and popup/window
// presentation. InventoryModel, BrowseState, and PathActions own their domains.
Panel {
  id: root
  moduleName: "miguelcorderocollar.loadglass"
  ipcTarget: "miguelcorderocollar.loadglass"
  manageIpc: false

  property var anchorItem: null
  property var hostWidget: null
  property var shell: null
  property var service: null
  property string omarchyPath: Quickshell.env("OMARCHY_PATH") || ""
  property alias searchText: browseState.searchText
  property alias kindFilter: browseState.kindFilter
  property alias clientFilter: browseState.clientFilter
  property alias scopeFilter: browseState.scopeFilter
  property alias originFilter: browseState.originFilter
  property alias selectedIndex: browseState.selectedIndex
  property bool windowRuleReady: false
  property bool pendingOpen: false
  // null keeps the current value; a string (even "") replaces it.
  property var pendingSearch: null
  property alias evidenceModeOverride: browseState.evidenceMode
  readonly property string actionStatus: pathActions.status
  readonly property bool actionStatusError: pathActions.statusError
  readonly property bool pathActionRunning: pathActions.running
  readonly property bool manageRunning: pathActions.manageRunning
  readonly property string actionSpinner: pathActions.spinner

  // app: an ordinary window the compositor tiles and your window rules
  // govern. window: a floating, centered window. popup: a panel on the bar.
  readonly property string presentation: {
    var configured = String(configuredSetting("presentation", "app") || "app").toLowerCase()
    return configured === "popup" || configured === "window" ? configured : "app"
  }
  readonly property bool windowed: root.presentation !== "popup"
  readonly property string windowTitle: root.presentation === "app" ? "Loadglass" : "Loadglass panel"
  readonly property var shellApi: root.shell || (root.bar ? root.bar.shell : null) || null
  readonly property var configEntry: configFile.entry
  readonly property bool canSaveSettings: root.shellApi !== null && typeof root.shellApi.updateEntryInline === "function"

  readonly property int windowWidth: Math.max(720, Math.min(1600,
    Number(configuredSetting("windowWidth", 1100)) || 1100))
  readonly property int windowHeight: Math.max(480, Math.min(1200,
    Number(configuredSetting("windowHeight", 760)) || 760))
  readonly property int popupWidth: Math.max(640, Math.min(1400,
    Number(configuredSetting("popupWidth", 960)) || 960))
  readonly property int popupHeight: Math.max(440, Math.min(900,
    Number(configuredSetting("popupHeight", 640)) || 640))
  readonly property int refreshIntervalSec: {
    var raw = Number(configuredSetting("refreshIntervalSec", 300))
    return isNaN(raw) ? 300 : Math.max(0, raw)
  }
  readonly property bool launcherEntry: SettingsLib.flag(configuredSetting("launcherEntry", true), true)
  readonly property bool notifyNewItems: SettingsLib.flag(configuredSetting("notifyNewItems", false), false)
  readonly property bool notifyDiagnostics: SettingsLib.flag(configuredSetting("notifyDiagnostics", false), false)
  // The footer key row. On by default here: the panel is keyboard-driven,
  // as Omarchy panels are. Keycaps inside buttons are never shown.
  readonly property bool showKeyHints: SettingsLib.flag(configuredSetting("showKeyHints", true), true)
  readonly property string browseStateRetention: {
    var configured = String(configuredSetting("browseStateRetention", "1 minute") || "")
      .toLowerCase().trim()
    if (configured === "never") return "never"
    if (configured === "always") return "always"
    if (configured === "5 minutes") return "5 minutes"
    if (configured === "15 minutes") return "15 minutes"
    return "1 minute"
  }
  readonly property string browseStateDebugText: browseState.debugText
  // Keep the defaults as ordinary properties and resolve them explicitly.
  // Some Quickshell loader paths populate settings after declarative bindings
  // have already evaluated, which otherwise leaves the initial browse state
  // stuck at the property's QML default.
  property string defaultKindFilter: "skill"
  readonly property var supportedKindFilters: inventoryModel.supportedKindFilters
  readonly property string effectiveKindFilter: inventoryModel.effectiveKindFilter
  property string defaultEvidenceMode: "mine"
  readonly property var supportedEvidenceModes: inventoryModel.supportedEvidenceModes
  readonly property string effectiveEvidenceMode: inventoryModel.effectiveEvidenceMode
  readonly property bool hyprlandAvailable:
    String(Quickshell.env("HYPRLAND_INSTANCE_SIGNATURE") || "") !== ""
  readonly property var externalService: service
    || (root.shell && typeof root.shell.serviceFor === "function"
      ? root.shell.serviceFor(root.moduleName) : null)
    || (root.bar && root.bar.shell && typeof root.bar.shell.serviceFor === "function"
      ? root.bar.shell.serviceFor(root.moduleName) : null)

  // The plugin's own strings (i18n/<code>.json), following the language
  // picked under Setup > Region > Language. Views reach it as
  // modelRoot.strings and call t()/tn() inside bindings, so a language
  // switch re-renders them live.
  Commons.Translations {
    id: translations
    directory: Qt.resolvedUrl("i18n")
  }
  readonly property var strings: translations
  // Records carry a few labels built once per scan (section titles, copy
  // labels); rebuild them when the language changes.
  Connections {
    target: translations
    function onStringsChanged() { inventoryModel.rebuildRecords() }
  }

  ConfigEntry {
    id: configFile
    moduleName: root.moduleName
    fallbackBarConfig: root.shellApi ? root.shellApi.barConfig : null
  }

  BrowseState {
    id: browseState
    defaultKindFilter: root.defaultKindFilter
    retention: root.browseStateRetention
  }

  // A standalone panel still works when loaded outside the normal shell host
  // (for example during plugin development). In the real shell this fallback
  // is inactive because the keep-loaded service is injected/shared instead.
  Service {
    id: localScanner
    active: !root.externalService
    settings: root.settings
    omarchyPath: root.omarchyPath
  }

  readonly property var scanner: root.externalService || localScanner
  readonly property var snapshot: scanner.snapshot
  readonly property var lastCompleteSnapshot: scanner.lastCompleteSnapshot
  readonly property bool scanning: scanner.scanning
  readonly property bool queuedRefresh: scanner.queuedRefresh
  readonly property string lastError: scanner.lastError
  readonly property string progressPhase: scanner.progressPhase
  readonly property string progressMessage: scanner.progressMessage
  readonly property string launcherStatus: String(scanner.launcherStatus || "")
  readonly property string spinner: scanner.spinner
  // "3/19" while sources are read: the scan toast's progress bar.
  readonly property string progressCount: String(scanner.progressCount || "")
  // A partial scan is a warning (amber clock); anything else is a failure.
  readonly property bool scanPartial: String(scanner.errorKey || "") === "scan.errorPartial"
    || (!!snapshot && !!snapshot.scan && snapshot.scan.status === "partial")
  readonly property bool scanFailed: lastError !== "" && String(scanner.errorKey || "") !== "scan.errorPartial"
  // A failed rescan's toast, until ✕; a new failure shows again.
  property string dismissedScanError: ""
  onScanningChanged: if (scanning) dismissedScanError = ""
  InventoryModel {
    id: inventoryModel
    snapshot: root.snapshot
    strings: translations
    omarchyPath: root.omarchyPath
    searchText: root.searchText
    kindFilter: root.kindFilter
    clientFilter: root.clientFilter
    scopeFilter: root.scopeFilter
    originFilter: root.originFilter
    defaultKindFilter: root.defaultKindFilter
    defaultEvidenceMode: root.defaultEvidenceMode
    evidenceModeOverride: root.evidenceModeOverride
    selectedIndex: root.selectedIndex
    homePath: Quickshell.env("HOME") || ""
    effectiveRows: effectiveResolver.current ? effectiveResolver.rowsById : null
  }

  EffectiveResolver {
    id: effectiveResolver
    cliExecutable: String(root.scanner && root.scanner.cliExecutable || "loadglass")
    snapshot: root.snapshot
    client: root.clientFilter
    kind: root.effectiveKindFilter
  }
  readonly property bool effectiveActive: effectiveResolver.active
  readonly property bool effectiveRunning: effectiveResolver.running
  readonly property string effectiveSpinner: effectiveResolver.spinner
  readonly property string effectiveError: effectiveResolver.errorKey === "effective.errorExit"
    ? translations.t("effective.errorExit").arg(effectiveResolver.errorDetail)
    : effectiveResolver.errorKey !== "" ? translations.t(effectiveResolver.errorKey)
    : effectiveResolver.error
  readonly property int effectiveLoadedCount: effectiveResolver.loadedCount
  readonly property var effectiveRows: effectiveResolver.rowsById

  // Best status across the occurrences merged into one row.
  function effectiveOf(record) {
    if (!effectiveResolver.active || !record) return { status: "", reason: "" }
    var ids = record.occurrenceIds && record.occurrenceIds.length > 0 ? record.occurrenceIds : [record.id]
    var order = ["effective", "disabled", "shadowed", "inactive"]
    var best = null
    for (var i = 0; i < ids.length; i++) {
      var row = root.effectiveRows[ids[i]]
      if (row && (!best || order.indexOf(row.status) < order.indexOf(best.status))) best = row
    }
    return best || { status: "", reason: "" }
  }

  HiddenAgents {
    id: hiddenAgents
    cliExecutable: String(root.scanner && root.scanner.cliExecutable || "loadglass")
    snapshot: root.snapshot
    // Hidden agents are applied by the CLI, so a change needs a rescan.
    onChanged: root.refresh()
  }
  readonly property var agentRows: hiddenAgents.rows
  readonly property bool agentsLoaded: hiddenAgents.loaded
  readonly property bool agentsRunning: hiddenAgents.running
  readonly property string agentsStep: hiddenAgents.step
  readonly property string agentsSpinner: hiddenAgents.spinner
  readonly property int agentsHiddenCount: hiddenAgents.hiddenCount
  readonly property string agentsError: hiddenAgents.errorKey === "agents.errorExit"
    ? translations.t("agents.errorExit").arg(hiddenAgents.errorDetail)
    : hiddenAgents.errorKey !== "" ? translations.t(hiddenAgents.errorKey)
    : hiddenAgents.error
  function loadAgents() { hiddenAgents.load() }
  function setAgentHidden(id, hide) { hiddenAgents.setHidden(id, hide) }
  function showAllAgents() { hiddenAgents.showAll() }
  // Keep the list's "installed" marks current after a rescan.
  onSnapshotChanged: if (root.settingsSheetOpen) hiddenAgents.load()

  // Skill update hints: the cached check on load, a fresh one on request.
  SkillUpdates {
    id: skillUpdates
    cliExecutable: String(root.scanner && root.scanner.cliExecutable || "loadglass")
    onFinished: root.skillCheckDone = true
  }
  // True after a check this session, so "All skills are up to date" shows once.
  property bool skillCheckDone: false
  // One per skill name, as the desktop and TUI count them: copies of a
  // skill in several places are one update.
  readonly property int skillUpdateCount: {
    var names = skillUpdates.names
    var revision = inventoryModel.recordsRevision
    var seen = {}
    root.records.forEach(function(record) {
      if (root.hasSkillUpdate(record)) seen[root.manageName(record)] = true
    })
    return Object.keys(seen).length
  }
  readonly property bool skillCheckCancelled: skillUpdates.cancelled
  // "2 sources couldn't be checked" (a partial result), and "Last check
  // failed" when the cache is an older good result kept after a failure.
  readonly property string skillUpdatesFailedSources: {
    var parts = []
    var count = skillUpdates.failedSources.length
    if (count > 0) parts.push(translations.tn("updates.failedCount", count).arg(Commons.I18n.formatNumber(count)))
    if (skillUpdates.lastFailed) parts.push(translations.t("updates.lastFailed"))
    return parts.join(" · ")
  }
  // The CLI's `errorCode` as this panel's own (translated) sentence.
  readonly property var updateCauseKeys: ({
    "npx-missing": "updates.cause.npx-missing",
    "timeout": "updates.cause.timeout",
    "network": "updates.cause.network",
    "lock-invalid": "updates.cause.lock-invalid",
    "tool-error": "updates.cause.tool-error",
    "parse": "updates.cause.parse",
    "sources-failed": "updates.cause.sources-failed"
  })
  readonly property bool skillUpdatesRunning: skillUpdates.running
  readonly property string skillUpdatesSpinner: skillUpdates.spinner
  readonly property string skillUpdatesProgress: {
    var step = translations.t("updates.step").arg(skillUpdates.stepNumber).arg(skillUpdates.steps.length)
    return translations.t("updates.checking") + " · " + step
      + (skillUpdates.detail !== "" ? " · " + skillUpdates.detail : "")
  }
  readonly property string skillUpdatesError: {
    var code = skillUpdates.errorCode
    var coded = Object.prototype.hasOwnProperty.call(root.updateCauseKeys, code)
    var cause = skillUpdates.errorKey === "updates.errorExit" || skillUpdates.errorKey === "updates.errorStart"
      ? translations.t(skillUpdates.errorKey).arg(skillUpdates.errorDetail)
      : skillUpdates.errorKey !== "" ? translations.t(skillUpdates.errorKey)
      : coded ? translations.t(root.updateCauseKeys[code])
      : skillUpdates.error
    if (cause === "") return ""
    var text = translations.t("updates.failed").arg(cause)
    // The raw detail comes second: the tool's own error line when the code
    // only says "the tool reported an error", else the last output line.
    var detail = coded && (code === "tool-error" || code === "lock-invalid") ? skillUpdates.error
      : coded && code !== "parse" ? "" : skillUpdates.errorOutput
    return detail !== "" ? text + " · " + detail.slice(0, 200) : text
  }
  readonly property string skillUpdatesChecked: {
    var minutes = skillUpdates.minutesAgo()
    if (minutes < 0) return ""
    if (minutes < 1) return translations.t("updates.checkedNow")
    if (minutes < 60) return translations.tn("updates.checkedMinutes", minutes).arg(Commons.I18n.formatNumber(minutes))
    var hours = Math.floor(minutes / 60)
    if (hours < 24) return translations.tn("updates.checkedHours", hours).arg(Commons.I18n.formatNumber(hours))
    var days = Math.floor(hours / 24)
    return translations.tn("updates.checkedDays", days).arg(Commons.I18n.formatNumber(days))
  }
  function hasSkillUpdate(record) {
    if (!record || record.kind !== "skill") return false
    if (record.installer !== "skills" || record.owner === "inactive") return false
    var name = root.manageName(record)
    return name !== "" && skillUpdates.has(name)
  }
  // The record's own dry-run-first update, as in the ⋯ menu.
  function updateSkill(record) {
    var actions = root.manageActions(record)
    for (var i = 0; i < actions.length; i++)
      if (actions[i].args[1] === "update") { root.runManage(actions[i].args, actions[i].runLabel); return }
  }
  function cancelSkillCheck() { skillUpdates.cancel() }

  // New-version notice (opt-in; the CLI does the checking). Views read
  // modelRoot.versionCheck directly.
  VersionCheck {
    id: versionCheckItem
    cliExecutable: String(root.scanner && root.scanner.cliExecutable || "loadglass")
  }
  readonly property var versionCheck: versionCheckItem

  PathActions {
    id: pathActions
    selectedRecord: root.selectedRecord
    strings: translations
    cliExecutable: String(root.scanner && root.scanner.cliExecutable || "loadglass")
    // A manage run may have added, removed, or updated skills. A declined
    // run changed nothing, so it needs no rescan.
    onManageFinished: {
      if (pathActions.manageResult === "declined") return
      // An update prunes the CLI's cache; read it again with the rescan.
      skillUpdates.reload()
      root.refresh()
    }
  }

  readonly property int recordsRevision: inventoryModel.recordsRevision
  readonly property var records: inventoryModel.records
  readonly property var availableClientIds: inventoryModel.availableClientIds
  // The CLI's agent list (`scan.clients`): labels, logos, manage targets.
  readonly property var clientInfo: inventoryModel.clientInfo
  readonly property var clientChoices: inventoryModel.clientChoices
  readonly property var scopeChoices: inventoryModel.scopeChoices
  readonly property var visibleRecords: inventoryModel.visibleRecords
  readonly property int secondaryRecordCount: inventoryModel.secondaryRecordCount
  readonly property var selectedRecord: inventoryModel.selectedRecord
  readonly property var kindTabs: inventoryModel.kindTabs
  readonly property var ownerTabs: inventoryModel.ownerTabs
  readonly property var kindCounts: inventoryModel.kindCounts
  readonly property var ownerCounts: inventoryModel.ownerCounts
  readonly property string searchElsewhere: inventoryModel.searchElsewhere
  readonly property int hiddenByFilters: inventoryModel.hiddenByFilters
  readonly property int mineCount: inventoryModel.mineCount
  function ownerSentence(record) { return inventoryModel.ownerSentence(record) }
  function stateLabel(state) { return inventoryModel.stateLabel(state) }
  function disableSentence(record) { return inventoryModel.disableSentence(record) }
  function removeSentence(record) { return inventoryModel.removeSentence(record) }
  function kindLabel(kind) { return inventoryModel.kindLabel(kind) }
  function scopeLabel(scope) { return inventoryModel.scopeLabel(scope) }
  function shortPath(path) { return inventoryModel.shortPath(path) }
  function copyRoot(path) { return inventoryModel.copyRoot(path) }
  function pluginParts(record) { return inventoryModel.pluginParts(record) }
  function pluginChildren(record) { return inventoryModel.pluginChildren(record) }
  function pluginOf(record) { return inventoryModel.pluginOf(record) }
  function pluginExtras(record) { return inventoryModel.pluginExtras(record) }

  // ---- Layout state shared by both surfaces.
  // One pane at a time (popup, or a narrow window): the surface in use says.
  readonly property bool onePane: root.presentation === "popup" ? compactSurface.onePane : windowContent.onePane
  // One pane: the selected record is open full width (✕ or Esc goes back).
  property bool detailOpen: false

  // ---- A plugin's contents, in its inspector. → (or Enter) moves the keys
  // into the list, ↑↓ move there, Enter opens the entry in the side slot.
  // -1: the keys move the main list.
  property int contentsIndex: -1
  readonly property var selectedContents: root.selectedRecord && root.selectedRecord.kind === "plugin"
    ? inventoryModel.pluginChildren(root.selectedRecord) : []
  function enterContents() {
    if (root.selectedContents.length === 0) return false
    root.contentsIndex = Math.max(0, Math.min(root.selectedContents.length - 1, root.contentsIndex))
    return true
  }

  // ---- The side slot: one of a plugin's skills or MCP servers, in the
  // inspector's place (✕ or Esc goes back to the plugin).
  property var sideRecord: null
  readonly property bool sideOpen: root.sideRecord !== null
  function openSide(record) {
    if (!record) return
    var children = root.selectedContents
    for (var i = 0; i < children.length; i++)
      if (children[i].kind === record.kind && children[i].id === record.id) root.contentsIndex = i
    root.sideRecord = record
  }
  function closeSide() { root.sideRecord = null }

  // ---- The skill reader (Read, Space): the CLI's files and read.
  SkillReader {
    id: skillReader
    cliExecutable: String(root.scanner && root.scanner.cliExecutable || "loadglass")
    snapshot: root.snapshot
  }
  readonly property var reader: skillReader
  property var readerRecord: null
  readonly property bool readerOpen: root.readerRecord !== null
  function canRead(record) {
    return !!record && record.kind === "skill" && String(record.id || "") !== ""
  }
  function openReader(record) {
    var target = record || root.selectedRecord
    if (!root.canRead(target)) return
    root.agentPopover = ""
    root.actionsMenuOpen = false
    root.readerRecord = target
    skillReader.open(target)
  }
  function closeReader() {
    root.readerRecord = null
    skillReader.close()
  }

  // Another record: the side slot closes, the contents cursor resets, and an
  // open reader follows the selection (another skill's SKILL.md) or closes.
  // A rescan hands over new objects for the same record, which changes
  // nothing here.
  property string lastSelectedKey: ""
  function recordKey(record) { return record ? record.kind + "|" + record.id : "" }

  // Jump to another record (a plugin's skill, or a skill's plugin): switch to
  // its kind and owner tab, clear the search, and select it. Filters that
  // would hide it are cleared too, so the jump always lands.
  function reveal(target) {
    if (!target) return
    root.resetPanes()
    var find = function() {
      var list = inventoryModel.visibleRecords
      for (var i = 0; i < list.length; i++)
        if (list[i].kind === target.kind && list[i].id === target.id) return i
      return -1
    }
    root.kindFilter = target.kind
    root.evidenceModeOverride = target.owner === "inactive" ? "inactive" : "all"
    root.searchText = ""
    compactSurface.setSearch("")
    windowContent.setSearch("")
    inventoryModel.rebuildVisibleRecords()
    var index = find()
    if (index < 0) {
      root.clientFilter = ""
      root.scopeFilter = ""
      root.originFilter = ""
      inventoryModel.rebuildVisibleRecords()
      index = find()
    }
    root.selectedIndex = Math.max(0, index)
    root.touchBrowseState()
  }
  // Open the reader on a skill by name or id, once the inventory has it
  // (a summon can arrive before the first scan).
  property var readRequest: null
  function readWhenScanned(name, file) {
    root.readRequest = { name: name, file: file }
    root.serveReadRequest()
  }
  function serveReadRequest() {
    var request = root.readRequest
    if (!request) return
    var match = null
    for (var i = 0; i < root.records.length && !match; i++) {
      var record = root.records[i]
      if (record.kind === "skill" && record.owner !== "inactive" && (record.id === request.name || record.name === request.name))
        match = record
    }
    if (!match) return
    root.readRequest = null
    root.reveal(match)
    root.openReader(root.selectedRecord)
    if (request.file !== "") skillReader.read(request.file, false)
  }
  onRecordsRevisionChanged: if (root.readRequest) Qt.callLater(root.serveReadRequest)

  // A new tab or owner shows the list again.
  function resetPanes() {
    root.detailOpen = false
    root.closeSide()
    root.contentsIndex = -1
  }
  function setKind(kind) {
    root.resetPanes()
    root.kindFilter = kind
    inventoryModel.rebuildVisibleRecords()
    root.selectedIndex = 0
    root.touchBrowseState()
  }
  function setOwner(owner) {
    root.resetPanes()
    root.evidenceModeOverride = owner
    inventoryModel.rebuildVisibleRecords()
    root.selectedIndex = 0
    root.touchBrowseState()
  }
  readonly property int activeFilterCount: inventoryModel.activeFilterCount
  readonly property string tooltip: scanning
    ? translations.t("bar.tooltipScanning")
    : lastError !== ""
      ? translations.t("bar.tooltipError").arg(lastError)
      : translations.t("bar.tooltip")

  function clientLabel(value) { return inventoryModel.clientLabel(value) }

  // Estimated always-on context of the skills in view (name + description
  // each harness keeps loaded), e.g. " · ~2.3k tokens always loaded".
  function contextSummary(records) {
    var tokens = 0
    var counted = 0
    for (var i = 0; i < (records || []).length; i++) {
      var record = records[i]
      if (record.kind !== "skill" || !(record.alwaysOnTokens >= 0)) continue
      if (record.owner === "inactive") continue
      tokens += record.alwaysOnTokens
      counted++
    }
    if (counted === 0) return ""
    return translations.tn("footer.alwaysLoaded", tokens).arg(root.tokenCount(tokens))
  }
  // "2.3k" or "840", with the language's decimal separator.
  function tokenCount(tokens) {
    var value = Number(tokens) || 0
    return value >= 1000
      ? translations.t("number.thousands").arg(Commons.I18n.formatNumber(Math.round(value / 100) / 10, 1))
      : Commons.I18n.formatNumber(value)
  }
  function identityLabel(record) { return inventoryModel.identityLabel(record) }
  function supportedClients(record) { return inventoryModel.supportedClients(record) }
  function isUserInstalledRecord(record) {
    return inventoryModel.isUserInstalledRecord(record)
  }
  function evidenceModeDescription() {
    return inventoryModel.evidenceModeDescription()
  }

  function evidenceModeLabel() {
    return inventoryModel.evidenceModeLabel()
  }

  function cycleEvidenceMode() {
    // Cycle through owner tabs that have records, plus Yours and All.
    var modes = root.supportedEvidenceModes.filter(function(mode) {
      return mode === "mine" || mode === "all" || (root.ownerCounts[mode] || 0) > 0
    })
    var current = inventoryModel.currentEvidenceMode()
    var index = modes.indexOf(current)
    root.evidenceModeOverride = modes[(index + 1) % modes.length]
    // Keep the list synchronized with the button label immediately after the
    // persisted alias changes, just like the kind filter path above.
    inventoryModel.rebuildVisibleRecords()
    root.selectedIndex = 0
    root.touchBrowseState()
  }

  // The shell injects settings into bar widgets only. A panel summoned by a
  // keybinding or the app launcher reads the same inline bar entry through
  // the scoped shell API (see Settings.js).
  function configuredSetting(name, fallback) {
    return SettingsLib.value(root.settings, root.configEntry, name, fallback)
  }

  // Write settings back to the plugin's entry in shell.json. The shell
  // replaces the whole entry, so merge with what is stored.
  function saveSettings(changes) {
    if (!root.canSaveSettings) return false
    var next = {}
    for (var key in root.configEntry) if (key !== "id") next[key] = root.configEntry[key]
    for (var change in changes) next[change] = changes[change]
    root.shellApi.updateEntryInline(root.moduleName, next)
    return true
  }

  function resolveDefaultKindFilter() {
    var configured = String(configuredSetting("defaultKind", "skill") || "skill")
      .toLowerCase().trim()
    var allowed = inventoryModel.supportedKindFilters
    return allowed.indexOf(configured) >= 0 ? configured : "skill"
  }

  function resolveDefaultEvidenceMode() {
    var configured = inventoryModel.normalizeOwner(configuredSetting("defaultEvidence", "mine"))
    return configured !== "" ? configured : "mine"
  }

  function applyConfiguredDefaults() {
    root.defaultKindFilter = root.resolveDefaultKindFilter()
    root.defaultEvidenceMode = root.resolveDefaultEvidenceMode()
  }

  function resetBrowseState() { browseState.reset() }
  function touchBrowseState() { browseState.touch() }
  function restoreBrowseStateIfNeeded() { browseState.restore() }

  function anchorScreen() {
    var anchor = root.anchorItem
    var anchorWindow = anchor ? anchor.QsWindow : null
    return anchorWindow && anchorWindow.screen ? anchorWindow.screen : null
  }
  readonly property color contentForeground: root.windowed
    ? Commons.Color.menu.text
    : (root.bar ? root.bar.foreground : Commons.Color.popups.text)
  readonly property color contentBackground: root.windowed
    ? Commons.Color.menu.background
    : (root.bar ? root.bar.background : Commons.Color.popups.background)
  readonly property string contentFontFamily: root.bar ? root.bar.fontFamily : Style.font.family

  onSettingsChanged: {
    root.applyConfiguredDefaults()
    if (root.externalService) root.externalService.settings = root.settings
  }

  onShellChanged: root.applyConfiguredDefaults()
  onConfigEntryChanged: root.applyConfiguredDefaults()
  onBarChanged: root.applyConfiguredDefaults()
  Component.onCompleted: root.applyConfiguredDefaults()

  // FloatingWindow is a normal desktop toplevel. On Hyprland it would
  // otherwise enter the current layout as a tiled org.quickshell window. Add
  // the rule before mapping it so the compositor can apply float + center from
  // the initial title, without touching the user's persistent config.
  // The rule carries the floating size too: the window object is reused
  // across presentations, so without it a window that was tiled before would
  // float at its old tiled size. A new size re-registers the (named) rule.
  readonly property string windowRuleCommand: "hl.window_rule({ name = 'miguelcorderocollar-loadglass-window', "
    + "match = { class = '^org.quickshell$', initial_title = '^Loadglass panel$' }, "
    + "float = true, center = true, size = { " + Math.round(windowSurface.implicitWidth) + ", "
    + Math.round(windowSurface.implicitHeight) + " } })"
  onWindowRuleCommandChanged: root.windowRuleReady = false

  Process {
    id: windowRuleProcess
    command: ["hyprctl", "eval", root.windowRuleCommand]
    running: false

    onExited: {
      root.windowRuleReady = true
      if (root.pendingOpen) {
        root.pendingOpen = false
        root.showPanel(root.pendingSearch)
      }
    }
  }

  // Summon payload: {"search": "...", "client": "claude", "kind": "skill|mcp|plugin|marketplace|diagnostic",
  // "owner": "mine|plugin|harness|distro|unknown|inactive|all", "settings": true, "welcome": true}.
  // Unknown values are ignored. The IPC target in Service.qml builds the
  // same payload, so both routes share these checks.
  property string pendingKind: ""
  property string pendingOwner: ""
  property var pendingClient: null
  property bool pendingSettings: false
  property bool pendingWelcome: false
  // {"read": "<skill name or id>", "file": "<path>"}: open the reader on it.
  property string pendingRead: ""
  property string pendingReadFile: ""

  // A search from a payload: plain text, no control characters, bounded.
  function sanitizeSearch(value) {
    return String(value).replace(/[\u0000-\u001f\u007f]/g, " ").slice(0, 200)
  }

  function open(payloadJson) {
    // A key left out of the payload keeps what the user had; an explicit
    // empty string clears it, so `{"search": ""}` resets the search.
    var requestedSearch = null
    root.pendingKind = ""
    root.pendingOwner = ""
    root.pendingClient = null
    root.pendingSettings = false
    root.pendingWelcome = false
    root.pendingRead = ""
    root.pendingReadFile = ""
    if (payloadJson) {
      try {
        var payload = JSON.parse(String(payloadJson).slice(0, 4096))
        if (payload && typeof payload.search === "string") requestedSearch = root.sanitizeSearch(payload.search)
        if (payload && typeof payload.kind === "string"
            && root.kindTabs.some(function(tab) { return tab.id === payload.kind }))
          root.pendingKind = payload.kind
        if (payload && typeof payload.owner === "string"
            && root.ownerTabs.some(function(tab) { return tab.id === payload.owner }))
          root.pendingOwner = payload.owner
        if (payload && typeof payload.client === "string" && /^[a-z0-9-]{0,40}$/.test(payload.client))
          root.pendingClient = payload.client
        if (payload && payload.settings === true) root.pendingSettings = true
        if (payload && payload.welcome === true) root.pendingWelcome = true
        if (payload && typeof payload.read === "string" && /^[A-Za-z0-9._:-]{1,120}$/.test(payload.read))
          root.pendingRead = payload.read
        if (payload && typeof payload.file === "string" && root.pendingRead !== "")
          root.pendingReadFile = root.sanitizeSearch(payload.file).slice(0, 400)
      } catch (error) { /* Ignore malformed summon payloads. */ }
    }
    // Only the floating window needs the session rule; the app window is
    // left to the compositor and the user's own rules.
    if (root.presentation === "window" && root.hyprlandAvailable && !root.windowRuleReady) {
      root.pendingSearch = requestedSearch
      root.pendingOpen = true
      if (!windowRuleProcess.running) windowRuleProcess.running = true
      return
    }
    root.showPanel(requestedSearch)
  }

  function showPanel(requestedSearch) {
    // Summoned again while already open (the app launcher, a keybinding):
    // bring the existing window forward instead of scanning again. The
    // background timer and Rescan keep the inventory fresh.
    var alreadyOpen = root.opened
    var viewRequested = root.pendingKind !== "" || root.pendingOwner !== "" || root.pendingClient !== null
      || root.pendingRead !== ""
    root.restoreBrowseStateIfNeeded()
    if (root.pendingKind !== "") root.setKind(root.pendingKind)
    if (root.pendingOwner !== "") root.setOwner(root.pendingOwner)
    if (root.pendingClient !== null) {
      root.clientFilter = root.pendingClient
      inventoryModel.rebuildVisibleRecords()
    }
    root.pendingClient = null
    root.pendingKind = ""
    root.pendingOwner = ""
    // A payload that asks for a view (search, kind, owner, client) shows
    // the list, so it closes a sheet left open; {"settings": true} opens one.
    if (root.pendingSettings) {
      root.addSheetOpen = false
      root.settingsSheetOpen = true
    } else if (requestedSearch !== null || viewRequested) {
      root.addSheetOpen = false
      root.settingsSheetOpen = false
    }
    // The welcome: on request, or once on a plain open.
    if (root.pendingWelcome
        || (!root.welcomeSeen && !root.welcomeShownThisSession && !root.pendingSettings
            && requestedSearch === null && !viewRequested))
      root.showWelcome()
    else if (requestedSearch !== null || viewRequested || root.pendingSettings)
      root.welcomeOpen = false
    root.pendingSettings = false
    root.pendingWelcome = false
    if (requestedSearch !== null && requestedSearch !== undefined) {
      root.searchText = requestedSearch
      root.touchBrowseState()
    }
    if (root.pendingRead !== "") root.readWhenScanned(root.pendingRead, root.pendingReadFile)
    root.pendingRead = ""
    root.pendingReadFile = ""
    root.controller.show()
    if (alreadyOpen) root.focusWindow()
    else root.refresh()
    Qt.callLater(function() {
      compactSurface.setSearch(root.searchText)
      windowContent.setSearch(root.searchText)
      // The welcome owns the keys while it is open; the main key handler is
      // blocked then, so focusing it would leave the keyboard nowhere.
      if (compactSurface.visible) compactSurface.focusKeys()
      if (windowSurface.visible) windowContent.focusKeys()
    })
  }

  // Switching presentation while open: close the old surface and reopen in
  // the new one so the window gets the right title and rules on map.
  onPresentationChanged: {
    if (!root.opened) return
    root.close()
    Qt.callLater(function() { root.open("") })
  }

  function openFromHotkey() { open("") }
  function close() { root.controller.hide() }
  // Closes the user asked for (Esc, the compositor closing the window) go
  // through the shell when it owns this panel, so its open state and the
  // next `shell toggle` stay in sync.
  function requestClose() {
    if (!root.hostWidget && root.shell && typeof root.shell.hide === "function")
      root.shell.hide(root.moduleName)
    else
      root.close()
  }
  // Esc: clear the search, then the filters. A popup or floating window then
  // closes; the app window stays, like any other app (close it with the
  // compositor's close-window key).
  // Open panes close first, one step at a time: the reader, the side slot,
  // the contents cursor, a record open full width.
  function dismiss() {
    if (root.readerOpen) { root.closeReader(); return }
    if (root.sideOpen) { root.closeSide(); return }
    if (root.contentsIndex >= 0) { root.contentsIndex = -1; return }
    if (root.onePane && root.detailOpen) { root.detailOpen = false; return }
    if (String(root.searchText || "") !== "") { root.clearSearch(); return }
    if (root.clientFilter !== "" || root.scopeFilter !== "" || root.originFilter !== "") {
      root.clearFilters()
      return
    }
    if (root.presentation !== "app") root.requestClose()
  }
  // Focus the open window, switching to its workspace. Found by class and
  // title among the compositor's clients: the desktop app is "Loadglass" too.
  function focusWindow() {
    if (!root.windowed || !root.hyprlandAvailable || focusProcess.running) return
    focusProcess.running = true
  }

  Process {
    id: focusProcess
    command: ["hyprctl", "clients", "-j"]
    running: false
    stdout: StdioCollector { id: focusClients }

    onExited: function(exitCode) {
      if (exitCode !== 0) return
      var clients = []
      try { clients = JSON.parse(focusClients.text) } catch (error) { return }
      var match = (clients || []).filter(function(client) {
        return client && client.class === "org.quickshell" && client.title === root.windowTitle
          && /^0x[0-9a-f]+$/.test(String(client.address))
      })[0]
      if (!match) return
      Quickshell.execDetached(["hyprctl", "dispatch",
        "hl.dsp.focus({ window = \"address:" + match.address + "\" })"])
    }
  }

  function closeForPopoutSwitch() { root.close() }
  function toggle() { root.opened ? root.close() : root.open("") }
  function refresh() { root.scanner.refresh() }
  function cancelScan() { root.scanner.cancel() }

  function copySelectedPath() { pathActions.copySelectedPath() }
  function openSelectedFile() { pathActions.openSelectedFile() }
  function openSelectedPath() { pathActions.openSelectedPath() }
  function copyText(value, label) { pathActions.copyText(value, label) }
  // The skills-CLI name of a record: its display name, else its folder.
  function manageName(record) {
    if (!record) return ""
    var name = String(record.name || "")
    if (/^[A-Za-z0-9._-]{1,100}$/.test(name)) return name
    var parts = String(record.path || "").split("/")
    var folder = parts.length >= 2 ? parts[parts.length - 2] : ""
    return /^[A-Za-z0-9._-]{1,100}$/.test(folder) ? folder : ""
  }

  // ---- Manage: every action runs `loadglass manage …` in a
  // terminal that prints the exact plan and asks before `--yes`. The CLI is
  // the only thing that changes disk; these helpers only build argv.

  readonly property var clientSkillDirs: root.snapshot && root.snapshot.scan
    && root.snapshot.scan.clientSkillDirs ? root.snapshot.scan.clientSkillDirs : ({})
  readonly property string homeDir: Quickshell.env("HOME") || ""
  property bool addSheetOpen: false
  property bool settingsSheetOpen: false

  // First-run welcome (WelcomeSheet.qml): shown once, on the first open
  // that does not ask for a specific view; saved as `welcomeSeen`.
  property bool welcomeOpen: false
  property bool welcomeShownThisSession: false
  readonly property bool welcomeSeen: SettingsLib.flag(configuredSetting("welcomeSeen", false), false)
  readonly property bool cliMissing: root.scanner.cliMissing === true
  // The welcome's numbers, from the snapshot only (Welcome.js).
  readonly property var welcomeStats: WelcomeLib.stats(inventoryModel.records,
    inventoryModel.availableClientIds, root.snapshot, root.clientLabel)
  function showWelcome() {
    root.addSheetOpen = false
    root.settingsSheetOpen = false
    root.welcomeShownThisSession = true
    root.welcomeOpen = true
  }
  // Skip or finish: either way it counts as seen.
  function closeWelcome() {
    root.welcomeOpen = false
    if (!root.welcomeSeen) root.saveSettings({ welcomeSeen: true })
  }
  property string addSheetMode: "skill"

  function linkTargets(record) { return inventoryModel.linkTargets(record) }
  function readersOf(record) { return inventoryModel.readersOf(record) }

  function displayPath(path) {
    var value = String(path || "")
    return root.homeDir !== "" && value.indexOf(root.homeDir + "/") === 0
      ? "~" + value.slice(root.homeDir.length) : value
  }

  function skillDirOf(client) { return root.displayPath(root.clientSkillDirs[client] || "") }

  // Buttons for the selected record, in order: [{label, tooltip, args, danger}].
  function manageActions(record) {
    var actions = []
    if (!record || record.owner === "inactive") return actions
    var name = manageName(record)
    if (record.kind === "skill" && name !== "") {
      if (record.installer === "skills") {
        var scoped = record.lockScope === "global" ? ["--global"] : []
        actions.push({ label: translations.t("manage.update"), danger: false,
          args: ["skills", "update", name].concat(scoped),
          runLabel: translations.t("manage.updateRun").arg(name),
          tooltip: translations.t("manage.updateTooltip") })
        actions.push({ label: translations.t("manage.remove"), danger: true,
          args: ["skills", "remove", name].concat(scoped),
          runLabel: translations.t("manage.removeRun").arg(name),
          tooltip: translations.t("manage.removeSkillTooltip") })
      }
      var locations = record.locations || []
      var unlinked = {}
      for (var i = 0; i < locations.length; i++) {
        var location = locations[i]
        var dir = root.clientSkillDirs[location.client]
        if (!location.isSymlink || location.scope !== "global" || !dir) continue
        if (location.installedBy !== "user" || unlinked[location.client]) continue
        if (String(location.path).indexOf(dir + "/") !== 0) continue
        unlinked[location.client] = true
        actions.push({ label: translations.t("manage.unlinkFrom").arg(root.clientLabel(location.client)),
          danger: true,
          args: ["unlink", name, "--from", location.client],
          runLabel: translations.t("manage.unlinkRun").arg(name).arg(root.clientLabel(location.client)),
          tooltip: translations.t("manage.unlinkTooltip").arg(root.skillDirOf(location.client)) })
      }
    } else if (record.kind === "mcp" && record.installedBy === "user"
               && /^[A-Za-z0-9._-]{1,100}$/.test(record.name) && root.availableClientIds[record.client]) {
      var mcpArgs = ["mcp", "remove", record.name, "--agent", record.client]
      if (record.scope === "global") mcpArgs.push("--global")
      actions.push({ label: translations.t("manage.remove"), danger: true, args: mcpArgs,
        runLabel: translations.t("manage.removeRun").arg(record.name),
        tooltip: translations.t("manage.removeMcpTooltip").arg(root.clientLabel(record.client)) })
    } else if (record.kind === "plugin") {
      actions = inventoryModel.pluginActions(record)
    }
    return actions
  }

  function pluginSteps(record) { return inventoryModel.pluginSteps(record) }

  function runManage(args, label) {
    root.switchRunning = ""
    pathActions.manageInTerminal(args, label)
  }

  // Per-agent on/off (ADR-023) from the inspector's "Read by" chips. The
  // state comes from the model (record.switches); this only builds argv.
  // `switchRunning` names the chip whose terminal is open, so only that
  // chip shows the spinner.
  property string switchRunning: ""
  // "Off in Codex": an agent that has the record off while others load it.
  function offIn(client) { return translations.t("detail.offIn").arg(root.clientLabel(client)) }
  function switchKey(record, client) { return record ? record.kind + "|" + record.id + "|" + client : "" }
  // { switchable, off, viaPlugin, file } for a reader, or null when it has no switch.
  function readerSwitch(record, client) {
    if (!record || (record.kind !== "skill" && record.kind !== "mcp")) return null
    var entry = record.switches ? record.switches[String(client)] : null
    if (!entry) return null
    var name = record.kind === "skill" ? manageName(record) : String(record.name || "")
    // A name the CLI would not take gets no switch at all.
    if (entry.switchable && !/^[A-Za-z0-9._-]{1,100}$/.test(name)) return null
    return entry
  }
  function toggleReader(record, client) {
    var entry = root.readerSwitch(record, client)
    if (!entry || !entry.switchable || root.manageRunning) return
    var name = record.kind === "skill" ? manageName(record) : String(record.name)
    var args = [record.kind === "skill" ? "skills" : "mcp", entry.off ? "enable" : "disable",
      name, "--client", String(client)]
    if (record.kind === "mcp" && entry.file !== "") args.push("--file", entry.file)
    var label = translations.t(entry.off ? "manage.switchOnRun" : "manage.switchOffRun")
      .arg(name).arg(root.clientLabel(client))
    root.runManage(args, label)
    if (root.manageRunning) root.switchRunning = root.switchKey(record, client)
  }

  // ---- The inspector's ⋯ menu and its sheets. Only items that apply to
  // the record appear (manage actions, link targets, paths); the menu, the
  // Remove sheet and the agent sheet only read these lists.
  property bool actionsMenuOpen: false
  // Where a right-click on a list row opened the menu ({x, y} in the
  // surface's body), or null when it hangs under the inspector's ⋯.
  property var actionsMenuAt: null
  property bool removeSheetOpen: false
  // "" (closed), "link" (add to an agent), "toggle" (on/off per agent) or
  // "keep" (keep one copy, link the others to it).
  property string agentSheetMode: ""
  property bool howSheetOpen: false
  property bool shortcutsOpen: false
  // The agent the inspector's popover is open for ("" when closed).
  property string agentPopover: ""
  readonly property bool overlayOpen: root.actionsMenuOpen || root.removeSheetOpen || root.agentSheetMode !== ""
    || root.howSheetOpen || root.shortcutsOpen || root.agentPopover !== ""
  onSelectedRecordChanged: {
    var key = root.recordKey(root.selectedRecord)
    if (key === root.lastSelectedKey) return
    root.lastSelectedKey = key
    if (root.actionsMenuOpen) root.actionsMenuOpen = false
    root.agentPopover = ""
    root.closeSide()
    root.contentsIndex = -1
    if (root.readerOpen) {
      if (root.canRead(root.selectedRecord)) root.openReader(root.selectedRecord)
      else root.closeReader()
    }
  }

  function openActionsMenu() {
    if (!root.selectedRecord || root.menuItems(root.selectedRecord).length === 0) return
    root.actionsMenuAt = null
    root.actionsMenuOpen = true
  }

  // Right-click on row `index`: select it (the inspector follows), then
  // open its menu at the pointer.
  function openActionsMenuAt(index, x, y) {
    if (root.removeSheetOpen || root.agentSheetMode !== "" || root.howSheetOpen || root.shortcutsOpen) return
    root.agentPopover = ""
    root.selectedIndex = index
    root.touchBrowseState()
    if (!root.selectedRecord || root.menuItems(root.selectedRecord).length === 0) return
    root.actionsMenuAt = { x: x, y: y }
    root.actionsMenuOpen = true
  }

  // Each item: { id, label, group: change|open|danger, danger, keys, ... }.
  function menuItems(record) {
    var items = []
    if (!record) return items
    var kind = record.kind
    var actions = root.manageActions(record)
    if (kind === "skill") {
      for (var a = 0; a < actions.length; a++)
        if (actions[a].args[1] === "update")
          items.push({ id: "manage", group: "change", label: translations.t("menu.update"),
            args: actions[a].args, runLabel: actions[a].runLabel, tooltip: actions[a].tooltip })
      if (root.linkTargets(record).length > 0)
        items.push({ id: "link", group: "change", label: translations.t("menu.addToAgent") })
    }
    if ((kind === "skill" || kind === "mcp") && root.switchClients(record).length > 0)
      items.push({ id: "toggle", group: "change", label: translations.t("menu.toggle") })
    if (root.keepableCopies(record).length > 0)
      items.push({ id: "keep", group: "change", label: translations.t("menu.keepCopy") })
    if (kind === "plugin") {
      for (var p = 0; p < actions.length; p++)
        if (!actions[p].danger)
          items.push({ id: "manage", group: "change", label: actions[p].label,
            args: actions[p].args, runLabel: actions[p].runLabel, tooltip: actions[p].tooltip })
    }
    if (root.howToTurnOff(record) !== null)
      items.push({ id: "how", group: "change", label: translations.t("menu.howToTurnOff") })

    var hasPath = String(record.path || "") !== ""
    if (root.canRead(record))
      items.push({ id: "read", group: "open", label: translations.t("reader.read"), keys: "space" })
    if (hasPath) {
      var isFile = !/\/$/.test(record.path) && /\.[A-Za-z0-9]{1,8}$/.test(record.path)
      if (kind === "mcp") {
        items.push({ id: "openFile", group: "open", label: translations.t("menu.openConfig") })
      } else {
        items.push({ id: "open", group: "open", label: translations.t("menu.openFolder"), keys: "↵" })
        if (isFile) items.push({ id: "openFile", group: "open", label: translations.t("menu.openFile") })
      }
      items.push({ id: "copyPath", group: "open", label: translations.t("menu.copyPath"), keys: "y" })
    }
    if (kind === "mcp" && String(record.endpoint || "") !== "")
      items.push({ id: "copyEndpoint", group: "open", label: translations.t("menu.copyEndpoint") })
    if (kind === "diagnostic" && String(record.recovery || "") !== "")
      items.push({ id: "copyFix", group: "open", label: translations.t("menu.copyFix") })
    if (root.pluginOf(record))
      items.push({ id: "plugin", group: "open", label: translations.t("menu.showPlugin"), keys: "p" })
    if (hasPath && ["skill", "mcp", "plugin"].indexOf(kind) >= 0)
      items.push({ id: "terminal", group: "open", label: translations.t("menu.openTui"), keys: "t" })

    // Always offered for what can live on disk: the sheet says where it can
    // go, or why it cannot and what to do instead.
    if (["skill", "mcp", "plugin"].indexOf(kind) >= 0 && record.owner !== "inactive")
      items.push({ id: "remove", group: "danger", danger: true, label: translations.t("menu.remove") })
    return items
  }

  function runMenuItem(item) {
    root.actionsMenuOpen = false
    var record = root.selectedRecord
    if (!item || !record) return
    switch (item.id) {
    case "manage": root.runManage(item.args, item.runLabel); break
    case "link": root.agentSheetMode = "link"; break
    case "toggle": root.agentSheetMode = "toggle"; break
    case "keep": root.agentSheetMode = "keep"; break
    case "how": root.howSheetOpen = true; break
    case "read": root.openReader(record); break
    case "open": root.openSelectedPath(); break
    case "openFile": pathActions.openSelectedFile(); break
    case "copyPath": root.copySelectedPath(); break
    case "copyEndpoint": root.copyText(record.endpoint, translations.t("action.copiedEndpoint")); break
    case "copyFix": root.copyText(record.recovery, translations.t("action.copiedFix")); break
    case "plugin": root.reveal(root.pluginOf(record)); break
    case "terminal": root.openInTerminal(); break
    case "remove": root.removeSheetOpen = true; break
    }
  }

  // The manual way to turn a record off, when no command can: { how,
  // file, steps } (steps from pluginSteps), or null.
  function howToTurnOff(record) {
    if (!record || ["skill", "mcp", "plugin"].indexOf(record.kind) < 0 || record.owner === "inactive") return null
    var steps = inventoryModel.pluginSteps(record)
    if (steps) return { how: "", file: "", steps: steps }
    if (String(record.how || "") === "") return null
    // A per-agent switch is the command; the instruction is not needed.
    if (root.switchClients(record).length > 0) return null
    // A plugin with Disable/Enable/Remove commands needs no instruction.
    if (record.kind === "plugin" && root.manageActions(record).length > 0) return null
    return { how: record.how, file: root.shortPath(record.configPath), steps: null }
  }

  // Where a record can be removed from, one row per place (a real folder no
  // tool owns gets a "copy:<client>" row, see copyRemovals): { key, clients,
  // where, method, args, runLabel, enabled, reason, covers, openFolder }.
  // `covers` names the rows a row already includes (the skills CLI removes
  // the copy every agent reads). A row with `openFolder` has no command:
  // the sheet offers to open the folder instead.
  function removePlaces(record) {
    var places = []
    if (!record || record.owner === "inactive") return places
    var actions = root.manageActions(record)
    for (var i = 0; i < actions.length; i++) {
      var action = actions[i]
      if (!action.danger) continue
      var verb = action.args[0] + " " + action.args[1]
      if (verb === "skills remove") {
        places.push({ key: "skills", clients: (record.readers || []).slice(), enabled: true, reason: "",
          where: root.shortPath(root.sourceFolder(record)),
          method: translations.t("remove.methodSkillsCli"), args: action.args, runLabel: action.runLabel,
          covers: "unlink" })
      } else if (action.args[0] === "unlink") {
        var client = String(action.args[3] || "")
        places.push({ key: "unlink:" + client, clients: [client], enabled: true, reason: "",
          where: root.skillDirOf(client), method: translations.t("remove.methodUnlink"),
          args: action.args, runLabel: action.runLabel, covers: "" })
      } else if (verb === "mcp remove") {
        places.push({ key: "mcp", clients: [record.client], enabled: true, reason: "",
          where: root.shortPath(record.configPath !== "" ? record.configPath : record.path),
          method: translations.t("remove.methodMcp"), args: action.args, runLabel: action.runLabel, covers: "" })
      } else if (action.args[0] === "plugin") {
        places.push({ key: "plugin", clients: [record.client], enabled: true, reason: "",
          where: root.shortPath(record.path),
          method: translations.t("remove.methodPlugin").arg(root.clientLabel(record.client)),
          args: action.args, runLabel: action.runLabel, covers: "" })
      }
    }
    // A real folder no tool owns: `skills remove NAME --from CLIENT` moves
    // it to a dated backup (every agent reading that folder loses it) that `undo-dedupe` restores. Refused (with the
    // reason) while another agent links to it.
    if (record.kind === "skill") places = places.concat(root.copyRemovals(record))
    // Where no command reaches, say why instead of offering a fake row:
    // the owner's reason (its plugin, Omarchy, the agent's own app), or no
    // command at all for a hand-placed copy, whose folder can be opened.
    if (places.length === 0 && ["skill", "mcp", "plugin"].indexOf(record.kind) >= 0) {
      var clients = record.kind === "skill" ? (record.readers || []).slice() : [record.client]
      var where = root.shortPath(record.kind === "skill" ? root.sourceFolder(record) : record.path)
      if (["in-client", "via-plugin", "via-owner", "no"].indexOf(record.canRemove) >= 0) {
        places.push({ key: "none", clients: clients, where: where, method: "", args: [], runLabel: "",
          covers: "", enabled: false, reason: inventoryModel.removeSentence(record), openFolder: false })
      } else {
        places.push({ key: "none", clients: clients, where: where, method: "", args: [], runLabel: "",
          covers: "", enabled: false, reason: "", openFolder: String(record.path || "") !== "" })
      }
    }
    return places
  }

  function copyRemovals(record) {
    var rows = []
    var name = manageName(record)
    if (name === "" || record.installer === "skills") return rows
    var locations = record.locations || []
    var folderOf = function(path) { return String(path || "").replace(/\/[^\/]*$/, "") }
    var seen = {}
    for (var i = 0; i < locations.length; i++) {
      var copy = locations[i]
      var from = String(copy.client || "")
      if (copy.isSymlink || ["user", "unknown", ""].indexOf(copy.installedBy) < 0) continue
      if (!/^[A-Za-z0-9._-]{1,100}$/.test(from) || seen[from + "|" + copy.scope]) continue
      seen[from + "|" + copy.scope] = true
      var real = folderOf(copy.canonicalPath || copy.path)
      var linked = []
      for (var j = 0; j < locations.length; j++) {
        var other = locations[j]
        if (other.isSymlink && folderOf(other.canonicalPath) === real && linked.indexOf(other.client) < 0)
          linked.push(other.client)
      }
      var args = ["skills", "remove", name, "--from", from]
      if (copy.scope === "global") args.push("--global")
      rows.push({ key: "copy:" + from, clients: (from === "shared" || copy.path === record.path) && (record.readers || []).length > 0
          ? (record.readers || []).slice() : [from],
        where: root.shortPath(folderOf(copy.path)), method: translations.t("remove.methodCopy"),
        args: args, runLabel: translations.t("manage.removeCopyRun").arg(name).arg(root.clientLabel(from)),
        covers: "", enabled: linked.length === 0,
        reason: linked.length === 0 ? "" : translations.t("remove.linkedFirst")
          .arg(linked.map(function(client) { return root.clientLabel(client) }).join(", ")),
        openFolder: false })
    }
    return rows
  }

  // The folder a skill's links point at: its first real (non-link) copy.
  function sourceFolder(record) {
    var locations = record.locations || []
    var path = String(record.path || "")
    for (var i = 0; i < locations.length; i++)
      if (locations[i].isSymlink !== true) { path = String(locations[i].path || ""); break }
    return path.replace(/\/SKILL\.md$/, "")
  }

  // What else goes with it, for the Remove sheet ("also removes …").
  function removeEffect(record) {
    if (!record || record.kind !== "plugin") return ""
    var parts = inventoryModel.pluginParts(record)
    return parts.length > 0
      ? translations.t("manage.pluginRemoveEffect").arg(record.name).arg(parts.join(" · "))
        .arg(root.clientLabel(record.client)) : ""
  }

  // Per-agent on/off for the icons, the menu and the toggles sheet: an
  // agent has the record off when its switch says so, or when the scan's
  // disabledFor does (another agent may still load it).
  function offFor(record, client) {
    if (!record) return false
    var entry = root.readerSwitch(record, client)
    if (entry && entry.off === true) return true
    return record.state !== "disabled" && (record.offClients || []).indexOf(String(client)) >= 0
  }
  // Separate copies the CLI can keep, one becoming the copy the others link
  // to (manage dedupe; the snapshot's group.canKeep).
  function keepableCopies(record) {
    if (!record || record.kind !== "skill" || record.copyCount < 2 || record.owner === "inactive") return []
    if (root.manageName(record) === "") return []
    return (record.locations || []).filter(function(location) {
      return location.canKeep === true && location.isSymlink !== true && String(location.path || "").indexOf("/") === 0
    })
  }

  // Agents whose switch a command can flip, in reader order.
  function switchClients(record) {
    if (!record || record.owner === "inactive") return []
    var readers = root.readersOf(record).installed
    return readers.filter(function(client) {
      var entry = root.readerSwitch(record, client)
      return !!entry && entry.switchable === true
    })
  }

  function linkSkill(record, client) {
    var name = manageName(record)
    if (name === "" || root.linkTargets(record).indexOf(client) < 0) return
    var args = ["link", name, "--to", client]
    // Different copies exist: link the one this row shows.
    if (record.duplicateKind === "copy" && /^[a-z0-9-]{1,40}$/.test(record.client))
      args.push("--from", record.client)
    root.runManage(args, translations.t("manage.linkRun").arg(name).arg(root.clientLabel(client)))
  }

  // Copies of one skill: keep this folder, link the others to it. The
  // terminal shows the CLI's dry-run plan (which files differ, the backup
  // folder) and asks before `--yes`.
  function dedupeKeep(record, location) {
    var name = manageName(record)
    var path = location ? String(location.path || "") : ""
    if (name === "" || path.indexOf("/") !== 0) return
    root.runManage(["dedupe", name, "--keep", path], translations.t("manage.dedupeRun").arg(name))
  }

  // Clients the add sheet offers: installed clients the upstream tool can
  // target, as the CLI's agent list says (`scan.clients[].skillsTarget` /
  // `mcpTarget`); skill installs also need a skills folder.
  function addTargets(mode) {
    var info = inventoryModel.clientInfo
    var result = mode === "mcp"
      ? Object.keys(root.availableClientIds).filter(function(client) {
          return info[client] && info[client].mcpTarget
        })
      : Object.keys(root.clientSkillDirs).filter(function(client) {
          return root.availableClientIds[client] && info[client] && info[client].skillsTarget
        })
    result.sort(function(left, right) { return root.clientLabel(left).localeCompare(root.clientLabel(right)) })
    return result
  }

  // Returns "" on success or the reason the input was refused.
  function installSkill(source, clients) {
    var value = String(source || "").trim()
    if (value.indexOf("~/") === 0 && root.homeDir !== "") value = root.homeDir + value.slice(1)
    var repo = /^[A-Za-z0-9][A-Za-z0-9_.-]{0,99}\/[A-Za-z0-9][A-Za-z0-9_.-]{0,99}(\/[A-Za-z0-9_.\/-]{1,200})?$/
    var url = /^https:\/\/[A-Za-z0-9.-]{1,253}(:[0-9]{1,5})?(\/[A-Za-z0-9._~%\/+-]*)?$/
    var local = /^\/[^\u0000-\u001f]{1,1000}$/
    if (value === "") return translations.t("add.errorSourceEmpty")
    if (!(repo.test(value) || url.test(value) || local.test(value)))
      return translations.t("add.errorSourceInvalid")
    if (!clients || clients.length === 0) return translations.t("add.errorNoClient")
    var args = ["skills", "add", value, "--global"]
    for (var i = 0; i < clients.length; i++) args.push("--agent", clients[i])
    root.runManage(args, translations.t("manage.installRun").arg(value))
    return ""
  }

  function addMcpServer(target, name, clients) {
    var value = String(target || "").trim()
    var serverName = String(name || "").trim()
    var url = /^https:\/\/[A-Za-z0-9.-]{1,253}(:[0-9]{1,5})?(\/[A-Za-z0-9._~%\/+-]*)?$/
    var npm = /^(@[a-z0-9][a-z0-9._-]{0,99}\/)?[a-z0-9][a-z0-9._-]{0,99}(@[A-Za-z0-9._-]{1,50})?$/
    if (value === "") return translations.t("add.errorTargetEmpty")
    if (!(url.test(value) || npm.test(value)))
      return translations.t("add.errorTargetInvalid")
    if (serverName !== "" && !/^[A-Za-z0-9._-]{1,100}$/.test(serverName))
      return translations.t("add.errorName")
    if (!clients || clients.length === 0) return translations.t("add.errorNoClient")
    var args = ["mcp", "add", value]
    if (serverName !== "") args.push("--name", serverName)
    args.push("--global")
    for (var i = 0; i < clients.length; i++) args.push("--agent", clients[i])
    root.runManage(args, translations.t("manage.addMcpRun").arg(serverName || value))
    return ""
  }

  // Read-only, so it runs in the background with its steps in the panel
  // instead of a terminal; the click is the opt-in to the network.
  function checkSkillUpdates() { root.skillCheckDone = false; skillUpdates.check() }
  function updateAllSkills() { root.runManage(["skills", "update", "--global"], translations.t("manage.updateAllRun")) }

  function openAddSheet(mode) {
    root.addSheetMode = mode === "mcp" ? "mcp" : root.effectiveKindFilter === "mcp" ? "mcp" : "skill"
    root.addSheetOpen = true
  }

  function openInTerminal() {
    var record = root.selectedRecord
    var owner = record && record.owner ? record.owner : root.effectiveEvidenceMode
    pathActions.openInTerminal(record ? record.kind : root.effectiveKindFilter, owner)
  }
  function openPath(path) { pathActions.openPath(path) }
  // The last scan's time for the clock button ("" before the first).
  readonly property string lastScanTime: {
    var completed = snapshot && snapshot.scan ? new Date(String(snapshot.scan.completedAt || "")) : null
    return completed && !isNaN(completed.getTime())
      ? completed.toLocaleTimeString(Qt.locale(Commons.I18n.formatLocale), Locale.ShortFormat) : ""
  }
  // The clock button's tooltip: when, what is always loaded, what the
  // filtered agent loads, and partial-scan issues.
  readonly property string scanTooltip: {
    var lines = []
    if (!snapshot) lines.push(translations.t("footer.noScan"))
    else lines.push(lastScanTime !== "" ? translations.t("footer.scannedAt").arg(lastScanTime) : translations.t("footer.scanned"))
    var context = contextSummary(visibleRecords)
    if (context !== "") lines.push(context)
    if (effectiveActive && !effectiveRunning && effectiveError === "")
      lines.push(translations.tn("filter.loads", effectiveLoadedCount)
        .arg(Commons.I18n.formatNumber(effectiveLoadedCount)).arg(facetLabel("client")))
    if (scanPartial) lines.push(translations.t("footer.partial"))
    else if (lastError !== "") lines.push(lastError)
    // An older CLI sends no agent catalog: names and icons fall back to ids.
    if (snapshot && Object.keys(clientInfo || {}).length === 0) lines.push(translations.t("footer.oldCli"))
    lines.push(translations.t("header.rescanTooltip") + " (r)")
    return lines.join("\n")
  }

  function switchPanel(direction) {
    if (root.bar && typeof root.bar.switchPanelFrom === "function")
      return root.bar.switchPanelFrom(root.hostWidget || root, direction)
    return false
  }

  // Generic panel summons do not have the bar button that normally anchors a
  // KeyboardPanel. Keep a tiny logical anchor so the popup can still use the
  // shell's screen-aware positioning instead of falling back to (0, 0).
  Item {
    id: popupAnchor
    width: 1
    height: 1
    visible: false
  }

  Timer {
    id: centerWindowTimer
    interval: 100
    repeat: false
    onTriggered: {
      if (root.opened && root.presentation === "window" && root.hyprlandAvailable)
        // Hyprland 0.55+ uses the Lua dispatcher form. Target the window by
        // title rather than focus: when another window still holds focus as
        // the timer fires, a bare center() would move that window instead and
        // leave this one partly off-screen.
        Quickshell.execDetached(["hyprctl", "dispatch",
          "hl.dsp.window.center({ window = hl.get_window('title:^Loadglass panel$') })"])
    }
  }

  function facetValues(facet) { return inventoryModel.facetValues(facet) }
  function facetLabel(facet) { return inventoryModel.facetLabel(facet) }
  function facetHelp(facet) { return inventoryModel.facetHelp(facet) }

  function cycleFacet(facet) {
    var values = facetValues(facet)
    var property = facet + "Filter"
    if (values.length === 0) {
      root[property] = ""
      root.touchBrowseState()
      return
    }
    var current = String(root[property] || "").toLowerCase()
    var index = -1
    for (var i = 0; i < values.length; i++) {
      if (values[i].toLowerCase() === current) { index = i; break }
    }
    root[property] = index >= 0 && index + 1 < values.length ? values[index + 1] : index < 0 ? values[0] : ""
    selectedIndex = 0
    root.touchBrowseState()
  }

  function cycleKind(direction) {
    root.resetPanes()
    var step = direction < 0 ? -1 : 1
    var kinds = root.supportedKindFilters
    var configured = String(root.kindFilter || "").toLowerCase().trim()
    var index = kinds.indexOf(configured)
    if (index < 0) index = kinds.indexOf(root.defaultKindFilter)
    root.kindFilter = kinds[(index + step + kinds.length) % kinds.length]
    // The persisted property is an alias owned by BrowseState. Rebuild once
    // after the assignment so the list and the label observe the same kind
    // during the same click, even while QML bindings are settling.
    inventoryModel.rebuildVisibleRecords()
    selectedIndex = 0
    root.touchBrowseState()
  }

  function moveSelection(delta) {
    if (root.contentsIndex >= 0) {
      var children = root.selectedContents
      root.contentsIndex = Math.max(0, Math.min(children.length - 1, root.contentsIndex + Number(delta || 0)))
      // An open side slot follows the cursor.
      if (root.sideOpen && children[root.contentsIndex]) root.sideRecord = children[root.contentsIndex]
      return
    }
    if (visibleRecords.length === 0) {
      selectedIndex = 0
      return
    }
    selectedIndex = Math.max(0, Math.min(visibleRecords.length - 1,
      selectedIndex + Number(delta || 0)))
    root.touchBrowseState()
  }

  function clearSearch() {
    searchText = ""
    compactSurface.setSearch("")
    windowContent.setSearch("")
    selectedIndex = 0
    root.touchBrowseState()
  }

  // x: clear the client and scope filters and the search. The kind and
  // owner tabs stay, so "N more here without the filter" lands here.
  function clearFilters() {
    clientFilter = ""
    scopeFilter = ""
    originFilter = ""
    clearSearch()
  }

  // Enter acts on the selection: the contents entry opens in the side slot,
  // a plugin with contents moves the keys into them, one pane opens the
  // record full width, else its folder opens. Space reads a skill (again:
  // closes the reader) and otherwise does what Enter does.
  function activateSelected(space) {
    var record = root.selectedRecord
    if (space === true && root.contentsIndex < 0 && root.canRead(record)) {
      if (root.readerOpen && root.recordKey(root.readerRecord) === root.recordKey(record)) root.closeReader()
      else root.openReader(record)
      return
    }
    if (root.contentsIndex >= 0) {
      root.openSide(root.selectedContents[root.contentsIndex])
      return
    }
    if (record && record.kind === "plugin" && root.enterContents()) {
      if (root.onePane) root.detailOpen = true
      return
    }
    if (root.onePane && !root.detailOpen && record) {
      root.detailOpen = true
      return
    }
    if (record && String(record.path || "") !== "") root.openSelectedPath()
  }

  // ← and →: on a plugin, → moves into its contents and ← back out (or
  // closes the side slot); elsewhere they switch the type tab.
  function sideways(dx) {
    if (dx > 0 && root.contentsIndex < 0 && root.selectedRecord && root.selectedRecord.kind === "plugin") {
      if (root.enterContents()) {
        if (root.onePane) root.detailOpen = true
        return
      }
    }
    if (dx < 0 && root.sideOpen) { root.closeSide(); return }
    if (dx < 0 && root.contentsIndex >= 0) { root.contentsIndex = -1; return }
    if (root.contentsIndex >= 0) return
    root.cycleKind(dx)
  }

  onVisibleRecordsChanged: {
    if (selectedIndex >= visibleRecords.length) selectedIndex = Math.max(0, visibleRecords.length - 1)
  }

  KeyboardPanel {
    id: compactPanel
    anchorItem: root.anchorItem || popupAnchor
    owner: root.hostWidget || root
    bar: root.bar || (root.shell ? root.shell.bar : null)
    screen: null
    open: root.opened && root.presentation === "popup"
    centerOnBar: root.anchorItem === null
    focusTarget: compactSurface.keyCatcher
    contentWidth: compactPanel.fittedContentWidth(root.popupWidth)
    contentHeight: compactPanel.fittedContentHeight(root.popupHeight, root.popupHeight)

    InventorySurface {
      id: compactSurface
      anchors.fill: parent
      modelRoot: root
      expanded: false
    }
  }

  // Generic summons use a logical anchor with no QsWindow. Defer the screen
  // fallback until the model has an actual entry so startup does not assign
  // `undefined` to KeyboardPanel's typed screen property.
  Binding {
    target: compactPanel
    property: "screen"
    when: root.anchorScreen() !== null
    value: root.anchorScreen()
  }

  Binding {
    target: compactPanel
    property: "screen"
    when: root.anchorScreen() === null && Quickshell.screens.length > 0
    value: Quickshell.screens.length > 0 ? Quickshell.screens[0] : null
  }

  FloatingWindow {
    id: windowSurface
    title: root.windowTitle
    // Match the themed floating-window pattern used by OmaPaper. Supplying an
    // opaque menu surface also prevents the native window buffer from showing
    // through with the compositor's default black background.
    color: Qt.rgba(Commons.Color.menu.background.r, Commons.Color.menu.background.g,
      Commons.Color.menu.background.b, 1)
    surfaceFormat.opaque: true
    // A centered floating window, never screen-filling: cap the configured
    // size to a share of the screen it opens on so the desktop stays visible
    // around it on small and large displays alike.
    readonly property var targetScreen: root.anchorScreen()
      || (Quickshell.screens.length > 0 ? Quickshell.screens[0] : null)
    implicitWidth: targetScreen
      ? Math.min(root.windowWidth, Math.round(targetScreen.width * 0.85))
      : root.windowWidth
    implicitHeight: targetScreen
      ? Math.min(root.windowHeight, Math.round(targetScreen.height * 0.75))
      : root.windowHeight
    minimumSize: Qt.size(Math.min(640, implicitWidth), Math.min(480, implicitHeight))
    visible: root.opened && root.windowed

    onVisibleChanged: {
      if (visible && root.presentation === "window") centerWindowTimer.restart()
      if (!visible && root.opened)
        root.requestClose()
    }

    InventorySurface {
      id: windowContent
      anchors.fill: parent
      modelRoot: root
      expanded: true
    }
  }
}
