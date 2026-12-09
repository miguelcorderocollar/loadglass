import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Compact, keyboard/mouse-selectable rows. Each row answers three questions
// at a glance: what it is (name + one-line summary), whether it is active
// (state dot), and who can load it (client marks).
Item {
  id: inventoryList

  required property var modelRoot
  required property color foreground
  required property string fontFamily
  property Item keyCatcher: null

  readonly property color mutedColor: Qt.rgba(foreground.r, foreground.g, foreground.b, 0.55)

  function clientIcon(client) {
    switch (normalizedClient(client)) {
    case "copilot": return Qt.resolvedUrl("assets/clients/copilot.svg")
    case "cowork": return Qt.resolvedUrl("assets/clients/microsoft-copilot.svg")
    case "claude": return Qt.resolvedUrl("assets/clients/claude.svg")
    case "claude-desktop": return Qt.resolvedUrl("assets/clients/claude-desktop.svg")
    case "codex": return Qt.resolvedUrl("assets/clients/codex.svg")
    case "cursor": return Qt.resolvedUrl("assets/clients/cursor.svg")
    case "opencode": return Qt.resolvedUrl("assets/clients/opencode.svg")
    case "vscode": return Qt.resolvedUrl("assets/clients/vscode.svg")
    case "gemini-cli": return Qt.resolvedUrl("assets/clients/gemini.svg")
    case "pi": return Qt.resolvedUrl("assets/clients/pi.svg")
    case "windsurf": return Qt.resolvedUrl("assets/clients/windsurf.svg")
    // Grok Bot shows the Grok mark; the Grok Build CLI the xAI mark, so the
    // two stay apart in a stack.
    case "grok-bot": return Qt.resolvedUrl("assets/clients/grok.svg")
    case "grok-build": return Qt.resolvedUrl("assets/clients/xai.svg")
    case "kiro-cli": return Qt.resolvedUrl("assets/clients/kiro.svg")
    case "zed": return Qt.resolvedUrl("assets/clients/zed.svg")
    case "cline-cli": return Qt.resolvedUrl("assets/clients/cline.svg")
    case "factory-droid": return Qt.resolvedUrl("assets/clients/factory.svg")
    case "qwen-code": return Qt.resolvedUrl("assets/clients/qwen.svg")
    case "junie": return Qt.resolvedUrl("assets/clients/junie.svg")
    case "kilo-code": return Qt.resolvedUrl("assets/clients/kilo-code.svg")
    case "antigravity": return Qt.resolvedUrl("assets/clients/antigravity.svg")
    }
    return ""
  }

  function normalizedClient(client) {
    var value = String(client || "").toLowerCase().trim()
    // Exact ids first, so `claude-desktop` stays apart from Claude Code.
    if (/^[a-z0-9-]{1,40}$/.test(value) && value !== "shared" && value !== "omarchy"
        && inventoryList.modelRoot.clientLabel(value) !== value) return value
    if (value.indexOf("cowork") !== -1) return "cowork"
    if (value.indexOf("copilot") !== -1) return "copilot"
    if (value.indexOf("claude") !== -1) return "claude"
    if (value.indexOf("codex") !== -1) return "codex"
    if (value.indexOf("cursor") !== -1) return "cursor"
    if (value.indexOf("opencode") !== -1 || value === "open code") return "opencode"
    if (value.indexOf("vscode") !== -1
        || value.indexOf("visual studio code") !== -1) return "vscode"
    return ""
  }

  // Only installed clients get an icon. Shared roots have no native owner;
  // show every installed client that reads them instead of a "Shared" label.
  function clientIdentities(record) {
    var values = []
    var seen = {}
    var available = inventoryList.modelRoot.availableClientIds || {}
    var hasAvailable = Object.keys(available).length > 0
    // Model data arrives as a QML sequence, not a JS Array, so copy by index.
    var candidates = []
    // Skills know their real readers (native owners plus the clients that
    // read a shared copy); everything else lists its clients.
    var readers = record && record.readers ? record.readers : []
    var listed = (readers.length || 0) > 0 ? readers : record && record.clients ? record.clients : []
    for (var l = 0; l < (listed.length || 0); l++) candidates.push(String(listed[l]))
    if (candidates.length === 0 && record && record.client) candidates.push(record.client)
    var shared = false
    for (var c = 0; c < candidates.length; c++) {
      if (String(candidates[c]).toLowerCase() === "shared") shared = true
      var normalized = normalizedClient(candidates[c])
      // Compatible-but-absent clients (Amp, Crush, …) get no icon here.
      if (hasAvailable && !available[normalized]) continue
      if (normalized !== "" && !seen[normalized]) {
        seen[normalized] = true
        values.push(normalized)
      }
    }
    if (shared) {
      var installed = Object.keys(available).sort()
      for (var i = 0; i < installed.length; i++) {
        if (!seen[installed[i]]) {
          seen[installed[i]] = true
          values.push(installed[i])
        }
      }
    }
    return values
  }

  function stateColor(record) {
    if (!record) return inventoryList.mutedColor
    if (record.kind === "diagnostic")
      return record.status === "error" ? Commons.Color.urgent : Commons.Color.flatColor("yellow", "#d6b25e")
    switch (record.state) {
    case "disabled":
    case "inactive": return inventoryList.mutedColor
    default: return Commons.Color.accent
    }
  }

  function subtitle(record) {
    if (!record) return ""
    var lead = record.disambiguator ? record.disambiguator + " · " : ""
    return lead + baseSubtitle(record)
  }

  function baseSubtitle(record) {
    if (record.kind === "plugin") {
      var parts = inventoryList.modelRoot.pluginParts(record).slice()
      if (record.marketplaceName !== "") parts.push(record.marketplaceName)
      var head = parts.join(" · ")
      return head !== "" ? head + (record.summary !== "" ? " — " + record.summary : "") : record.summary
    }
    if (record.kind === "mcp")
      return record.transport + " · " + (record.endpoint !== ""
        ? inventoryList.modelRoot.shortPath(record.endpoint) : record.summary)
    var text = String(record.summary || "").replace(/\s+/g, " ").trim()
    // Copies with different content share a name; lead with where each lives.
    if (record.kind === "skill" && record.drift !== "none" && record.copyCount > 1)
      return inventoryList.modelRoot.copyRoot(record.path) + (text !== "" ? " — " + text : "")
    return text !== "" ? text : inventoryList.modelRoot.shortPath(record.path)
  }

  // State word, only when it says something the tab does not: loaded rows
  // carry no word, and the Inactive tab does not repeat "inactive". Returns
  // a code; badgeLabel() is what the row shows.
  function badge(record) {
    if (!record) return ""
    if (record.kind === "diagnostic") return record.status
    var effective = inventoryList.modelRoot.effectiveOf(record)
    if (effective.status === "shadowed") return "shadowed"
    if (effective.status === "inactive") return "notLoaded"
    if (record.state === "disabled") return "disabled"
    if (record.state === "inactive" && inventoryList.modelRoot.effectiveEvidenceMode !== "inactive") return "inactive"
    return ""
  }

  function badgeLabel(code) {
    var strings = inventoryList.modelRoot.strings
    switch (code) {
    case "": return ""
    case "shadowed": return strings.t("badge.shadowed")
    case "notLoaded": return strings.t("badge.notLoaded")
    case "disabled": return strings.t("badge.disabled")
    case "inactive": return strings.t("badge.inactive")
    case "error": return strings.t("badge.error")
    case "warning": return strings.t("badge.warning")
    // Other diagnostic severities come from the CLI as written.
    default: return code
    }
  }

  // Warnings sit apart from state, with a glyph, in the warning colour.
  function warning(record) {
    return record && record.hasSecretRisk ? "⚠ " + inventoryList.modelRoot.strings.t("badge.secret") : ""
  }

  // One notation for copies: ×N locations, ≠ when their content differs.
  function copies(record) {
    if (!record) return ""
    var count = Math.max(record.copyCount || 1, record.duplicateLocationCount || 1)
    if (count < 2) return ""
    return "×" + Commons.I18n.formatNumber(count) + (record.copyCount > 1 && record.drift !== "none" ? " ≠" : "")
  }

  ListView {
    id: recordList
    anchors.fill: parent
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    spacing: Style.space(2)
    model: {
      // Re-evaluate the JS-array model when the scanner publishes a snapshot.
      var revision = inventoryList.modelRoot.recordsRevision
      return inventoryList.modelRoot.visibleRecords
    }
    currentIndex: inventoryList.modelRoot.selectedIndex
    highlightMoveDuration: 0
    onCurrentIndexChanged: {
      if (currentIndex >= 0 && currentIndex < count)
        positionViewAtIndex(currentIndex, ListView.Contain)
    }

    ScrollBar.vertical: ScrollBar {
      policy: recordList.contentHeight > recordList.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
    }

    section.property: "section"
    section.criteria: ViewSection.FullString
    section.delegate: Item {
      required property string section
      width: recordList.width
      height: section === "" ? 0 : sectionLabel.implicitHeight + Style.space(14)
      visible: section !== ""

      Text {
        id: sectionLabel
        anchors.left: parent.left
        anchors.leftMargin: Style.space(10)
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Style.space(4)
        textFormat: Text.PlainText
        text: parent.section.toUpperCase()
        color: inventoryList.foreground
        opacity: 0.5
        font.family: inventoryList.fontFamily
        font.pixelSize: Style.font.caption
        font.bold: true
        font.letterSpacing: 0.6
        elide: Text.ElideRight
        width: parent.width - Style.space(20)
      }
    }

    delegate: Item {
      id: row
      required property var modelData
      required property int index
      readonly property bool selected: index === inventoryList.modelRoot.selectedIndex
      readonly property var identities: inventoryList.clientIdentities(modelData)
      readonly property string badgeText: inventoryList.badge(modelData)
      readonly property string warningText: inventoryList.warning(modelData)
      readonly property string copiesText: inventoryList.copies(modelData)
      readonly property bool faded: modelData.state === "inactive"
        || ["shadowed", "inactive"].indexOf(inventoryList.modelRoot.effectiveOf(modelData).status) >= 0

      width: recordList.width - (recordList.ScrollBar.vertical.visible ? Style.space(8) : 0)
      height: column.implicitHeight + Style.space(12)

      Rectangle {
        anchors.fill: parent
        radius: Style.cornerRadius
        // The kit's state fills follow the theme's selection and hover tokens.
        color: row.selected ? Style.selectedFillFor(inventoryList.foreground, Commons.Color.accent, Commons.Color.urgent)
          : rowMouse.containsMouse ? Style.hoverFillFor(inventoryList.foreground, Commons.Color.accent, Commons.Color.urgent)
          : "transparent"
      }

      Rectangle {
        visible: row.selected
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.topMargin: Style.space(6)
        anchors.bottomMargin: Style.space(6)
        width: Math.max(2, Style.space(2))
        radius: width / 2
        color: Commons.Color.accent
      }

      Rectangle {
        id: stateDot
        x: Style.space(12)
        y: Style.space(6) + nameText.height / 2 - height / 2
        width: Style.space(7)
        height: width
        radius: width / 2
        color: row.modelData.state === "disabled" || row.faded ? "transparent" : inventoryList.stateColor(row.modelData)
        border.color: inventoryList.stateColor(row.modelData)
        border.width: Math.max(1, Style.space(1.5))
      }

      Column {
        id: column
        x: stateDot.x + stateDot.width + Style.space(10)
        y: Style.space(6)
        width: row.width - x - trailing.width - Style.space(14)
        spacing: Style.space(2)
        opacity: row.faded ? 0.55 : 1

        Text {
          id: nameText
          width: parent.width
          textFormat: Text.PlainText
          text: row.modelData.name
          color: inventoryList.foreground
          font.family: inventoryList.fontFamily
          font.pixelSize: Style.font.body
          font.bold: row.selected
          elide: Text.ElideRight
        }

        Text {
          width: parent.width
          textFormat: Text.PlainText
          text: inventoryList.subtitle(row.modelData)
          color: inventoryList.foreground
          opacity: 0.55
          font.family: inventoryList.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
          maximumLineCount: 1
        }
      }

      Row {
        id: trailing
        anchors.right: parent.right
        anchors.rightMargin: Style.space(10)
        y: Style.space(6) + nameText.height / 2 - height / 2
        spacing: Style.space(8)
        opacity: row.faded ? 0.55 : 1

        Text {
          visible: row.warningText !== ""
          anchors.verticalCenter: parent.verticalCenter
          textFormat: Text.PlainText
          text: row.warningText
          color: Commons.Color.flatColor("yellow", "#d6b25e")
          font.family: inventoryList.fontFamily
          font.pixelSize: Style.font.caption
        }

        Text {
          visible: row.badgeText !== ""
          anchors.verticalCenter: parent.verticalCenter
          textFormat: Text.PlainText
          text: inventoryList.badgeLabel(row.badgeText)
          color: row.badgeText === "error" ? Commons.Color.urgent
            : row.badgeText === "warning" ? Commons.Color.flatColor("yellow", "#d6b25e")
            : inventoryList.foreground
          opacity: row.badgeText === "error" || row.badgeText === "warning" ? 1 : 0.6
          font.family: inventoryList.fontFamily
          font.pixelSize: Style.font.caption
        }

        Text {
          visible: row.copiesText !== ""
          anchors.verticalCenter: parent.verticalCenter
          textFormat: Text.PlainText
          text: row.copiesText
          color: row.copiesText.indexOf("≠") !== -1 ? Commons.Color.flatColor("yellow", "#d6b25e") : inventoryList.foreground
          opacity: row.copiesText.indexOf("≠") !== -1 ? 1 : 0.5
          font.family: inventoryList.fontFamily
          font.pixelSize: Style.font.caption
        }

        ClientLogoStack {
          anchors.verticalCenter: parent.verticalCenter
          strings: inventoryList.modelRoot.strings
          visible: row.identities.length > 0
          identities: row.identities
          dimmed: modelData.offClients || []
          offTip: inventoryList.modelRoot.offIn
          iconForClient: inventoryList.clientIcon
          foreground: inventoryList.foreground
          fontFamily: inventoryList.fontFamily
          markSize: Style.space(15)
          // Side by side, not stacked: each logo must stay recognisable.
          overlap: Style.space(18)
          maxVisible: 4

          HoverHandler { id: logoHover }
          PanelToolTip {
            visible: logoHover.hovered
            text: inventoryList.modelRoot.strings.t("list.readBy").arg(row.identities.map(function(client) {
              return inventoryList.modelRoot.clientLabel(client)
            }).join(", "))
          }
        }
      }

      MouseArea {
        id: rowMouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: {
          inventoryList.modelRoot.selectedIndex = row.index
          inventoryList.modelRoot.touchBrowseState()
          if (inventoryList.keyCatcher) inventoryList.keyCatcher.forceActiveFocus()
        }
      }

      Accessible.role: Accessible.ListItem
      Accessible.name: row.modelData.name
      Accessible.description: [inventoryList.modelRoot.stateLabel(row.modelData.state),
        inventoryList.subtitle(row.modelData)].filter(function(part) { return part !== "" }).join(", ")
      Accessible.selected: row.selected
    }
  }

  // Empty, loading, and error states explain what happened and what to do,
  // naming the filter that hides things when one does. Each way out is a
  // button as well as a key.
  function emptyState() {
    var m = inventoryList.modelRoot
    var strings = m.strings
    var query = m.searchText.trim()
    var kind = m.effectiveKindFilter
    var filters = []
    if (m.clientFilter !== "") filters.push(m.clientLabel(m.clientFilter))
    if (m.scopeFilter !== "") filters.push(strings.t("empty.scopeFilter").arg(m.scopeLabel(m.scopeFilter)))
    var filterText = filters.join(" · ")
    var actions = []
    if (m.scanning && m.records.length === 0)
      return { glyph: m.spinner, tone: "accent", title: strings.t("empty.scanning"), hint: m.progressMessage, actions: [] }
    if (m.lastError !== "" && m.records.length === 0)
      return { glyph: "!", tone: "urgent", title: strings.t("empty.failed"),
        hint: m.lastError + "\n" + strings.t("empty.failedHint"),
        actions: [{ id: "rescan", label: strings.t("header.rescan"), keys: "r" }] }
    if (kind === "diagnostic" && query === "" && filterText === "")
      return { glyph: "✓", tone: "ok", title: strings.t("empty.noIssues"),
        hint: strings.t("empty.noIssuesHint"), actions: [] }
    var lines = []
    if (m.hiddenByFilters > 0) {
      lines.push(strings.tn("empty.hiddenByFilters", m.hiddenByFilters)
        .arg(Commons.I18n.formatNumber(m.hiddenByFilters)).arg(filterText))
      actions.push({ id: "clearFilters", label: strings.t("empty.clearFilters"), keys: "x" })
    }
    if (query !== "" && m.searchElsewhere !== "")
      lines.push(strings.t("empty.matchesElsewhere").arg(m.searchElsewhere))
    if (query !== "") actions.push({ id: "clearSearch", label: strings.t("empty.clearSearch"), keys: "esc" })
    if (lines.length === 0 && query === "") lines.push(kind === "marketplace" || kind === "diagnostic"
      ? strings.t("empty.switchKind") : strings.t("empty.switchOwner"))
    var title = query !== ""
      ? (filterText !== "" ? strings.t("empty.noMatchFiltered").arg(filterText).arg(query)
        : strings.t("empty.noMatch").arg(query))
      : (filterText !== "" ? strings.t("empty.nothingFiltered").arg(filterText) : strings.t("empty.nothing"))
    return { glyph: "∅", tone: "accent", title: title, hint: lines.join("\n"), actions: actions }
  }

  function runEmptyAction(id) {
    var m = inventoryList.modelRoot
    if (id === "clearFilters") m.clearFilters()
    else if (id === "clearSearch") m.clearSearch()
    else if (id === "rescan") m.refresh()
    if (inventoryList.keyCatcher) inventoryList.keyCatcher.forceActiveFocus()
  }

  Column {
    id: emptyColumn
    readonly property var emptyInfo: inventoryList.emptyState()
    anchors.centerIn: parent
    width: Math.min(parent.width - Style.space(40), Style.space(460))
    spacing: Style.space(8)
    visible: recordList.count === 0

    Text {
      anchors.horizontalCenter: parent.horizontalCenter
      textFormat: Text.PlainText
      text: emptyColumn.emptyInfo.glyph
      color: emptyColumn.emptyInfo.tone === "urgent" ? Commons.Color.urgent
        : emptyColumn.emptyInfo.tone === "ok" ? Commons.Color.flatColor("green", "#6fba7a") : Commons.Color.accent
      font.family: inventoryList.fontFamily
      font.pixelSize: Style.font.display
    }

    Text {
      width: parent.width
      horizontalAlignment: Text.AlignHCenter
      wrapMode: Text.WordWrap
      textFormat: Text.PlainText
      text: emptyColumn.emptyInfo.title
      color: inventoryList.foreground
      font.family: inventoryList.fontFamily
      font.pixelSize: Style.font.body
    }

    Text {
      visible: text !== ""
      width: parent.width
      horizontalAlignment: Text.AlignHCenter
      wrapMode: Text.WordWrap
      textFormat: Text.PlainText
      text: emptyColumn.emptyInfo.hint
      color: inventoryList.foreground
      opacity: 0.55
      font.family: inventoryList.fontFamily
      font.pixelSize: Style.font.caption
      lineHeight: 1.3
    }

    // The ways out, as buttons with their key beside them.
    Row {
      id: emptyActions
      visible: emptyColumn.emptyInfo.actions.length > 0
      anchors.horizontalCenter: parent.horizontalCenter
      spacing: Style.space(14)
      topPadding: Style.space(4)

      Repeater {
        model: emptyColumn.emptyInfo.actions
        delegate: Row {
          required property var modelData
          spacing: Style.space(6)

          Button {
            anchors.verticalCenter: parent.verticalCenter
            text: modelData.label
            bordered: true
            foreground: inventoryList.foreground
            fontFamily: inventoryList.fontFamily
            fontSize: Style.font.caption
            Accessible.name: modelData.label
            onClicked: inventoryList.runEmptyAction(modelData.id)
          }

          KeyCap {
            anchors.verticalCenter: parent.verticalCenter
            keys: modelData.keys
            foreground: inventoryList.foreground
            fontFamily: inventoryList.fontFamily
          }
        }
      }
    }
  }
}
