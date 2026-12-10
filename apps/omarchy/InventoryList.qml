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

  // A right-click on row `index`, in scene coordinates.
  signal menuRequested(int index, real sceneX, real sceneY)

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
    case "crush": return Qt.resolvedUrl("assets/clients/crush.svg")
    case "amp": return Qt.resolvedUrl("assets/clients/amp.svg")
    case "roo-code": return Qt.resolvedUrl("assets/clients/roo-code.svg")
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

  // Status badges, only when they add something: off, separate copies
  // whose contents differ, a secret in the config. Identical copies and
  // links are not news here; the inspector still lists them.
  // [{ text, tone }]
  function badges(record) {
    if (!record) return []
    var strings = inventoryList.modelRoot.strings
    var result = []
    // A newer version upstream, from the last update check.
    if (inventoryList.modelRoot.hasSkillUpdate(record))
      result.push({ text: strings.t("updates.badge"), tone: "accent", glyph: "↑" })
    var code = inventoryList.badge(record)
    if (code !== "") {
      var tone = code === "error" ? "danger" : code === "warning" ? "warn" : "muted"
      result.push({ text: inventoryList.badgeLabel(code), tone: tone,
        glyph: code === "disabled" ? "○" : tone === "muted" ? "" : "⚠" })
    }
    if (record.kind === "skill" && record.copyCount > 1 && record.drift !== "none")
      result.push({ text: strings.tn("list.copiesDiffer", record.copyCount)
        .arg(Commons.I18n.formatNumber(record.copyCount)), tone: "warn", glyph: "≠" })
    if (record.hasSecretRisk) result.push({ text: strings.t("badge.secret"), tone: "warn", glyph: "⚠" })
    return result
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
      // What an open plugin brings: indented, no agent marks (the plugin
      // row shows them once).
      readonly property bool child: (modelData.depth || 0) > 0
      readonly property bool opens: inventoryList.modelRoot.effectiveKindFilter === "plugin"
        && inventoryList.modelRoot.pluginOpens(modelData)
      readonly property bool open: opens && inventoryList.modelRoot.pluginIsOpen(modelData)
      // Under the last row of an open plugin: what has no row of its own
      // (agents, commands, hooks).
      readonly property string extras: {
        var rows = inventoryList.modelRoot.visibleRecords
        var next = rows[index + 1]
        var last = !next || (next.depth || 0) === 0
        if (!last || !(child || open)) return ""
        var plugin = modelData
        if (child) {
          for (var i = index - 1; i >= 0; i--)
            if ((rows[i].depth || 0) === 0) { plugin = rows[i]; break }
        }
        return inventoryList.modelRoot.pluginExtras(plugin).join(" · ")
      }
      readonly property real indent: child ? Style.space(22) : 0
      readonly property var identities: child ? [] : inventoryList.clientIdentities(modelData)
      readonly property var badgeList: inventoryList.badges(modelData)
      readonly property bool faded: modelData.state === "inactive"
        || ["shadowed", "inactive"].indexOf(inventoryList.modelRoot.effectiveOf(modelData).status) >= 0

      width: recordList.width - (recordList.ScrollBar.vertical.visible ? Style.space(8) : 0)
      height: column.implicitHeight + Style.space(12) + (extrasText.visible ? extrasText.height + Style.space(4) : 0)

      Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        height: column.implicitHeight + Style.space(12)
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
        anchors.topMargin: Style.space(6)
        height: column.implicitHeight
        width: Math.max(2, Style.space(2))
        radius: width / 2
        color: Commons.Color.accent
      }

      Text {
        id: chevron
        visible: row.opens
        x: Style.space(8)
        anchors.verticalCenter: stateDot.verticalCenter
        textFormat: Text.PlainText
        text: row.open ? "▾" : "▸"
        color: inventoryList.foreground
        opacity: 0.55
        font.family: inventoryList.fontFamily
        font.pixelSize: Style.font.body
      }

      Rectangle {
        id: stateDot
        x: (row.opens ? Style.space(24) : Style.space(12)) + row.indent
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
          text: row.child
            ? inventoryList.modelRoot.kindLabel(row.modelData.kind) + " · " + inventoryList.subtitle(row.modelData)
            : inventoryList.subtitle(row.modelData)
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

        Repeater {
          model: row.badgeList
          delegate: Badge {
            required property var modelData
            anchors.verticalCenter: parent.verticalCenter
            text: modelData.text
            tone: modelData.tone
            glyph: modelData.glyph
            foreground: inventoryList.foreground
            fontFamily: inventoryList.fontFamily
          }
        }

        // The agents that read it, side by side; faded where it is off.
        Row {
          anchors.verticalCenter: parent.verticalCenter
          spacing: Style.space(6)
          visible: row.identities.length > 0

          Repeater {
            model: row.identities.slice(0, 4)
            delegate: AgentIcon {
              required property var modelData
              clientId: String(modelData)
              iconForClient: inventoryList.clientIcon
              foreground: inventoryList.foreground
              fontFamily: inventoryList.fontFamily
              label: inventoryList.modelRoot.clientLabel(modelData)
              offWord: inventoryList.modelRoot.strings.t("detail.offWord")
              off: inventoryList.modelRoot.offFor(row.modelData, clientId)
              markSize: Style.space(16)
              hitSize: Style.space(18)
            }
          }
          Text {
            visible: row.identities.length > 4
            anchors.verticalCenter: parent.verticalCenter
            textFormat: Text.PlainText
            text: "+" + Commons.I18n.formatNumber(row.identities.length - 4)
            color: inventoryList.foreground
            opacity: 0.6
            font.family: inventoryList.fontFamily
            font.pixelSize: Style.font.caption
            HoverHandler { id: moreHover }
            PanelToolTip {
              visible: moreHover.hovered
              text: inventoryList.modelRoot.strings.t("list.readBy").arg(row.identities.map(function(client) {
                return inventoryList.modelRoot.clientLabel(client)
              }).join(", "))
            }
          }
        }
      }

      Text {
        id: extrasText
        visible: row.extras !== ""
        x: Style.space(12) + Style.space(22) + Style.space(17)
        y: column.implicitHeight + Style.space(12)
        width: row.width - x - Style.space(10)
        textFormat: Text.PlainText
        text: row.extras
        color: inventoryList.foreground
        opacity: 0.5
        font.family: inventoryList.fontFamily
        font.pixelSize: Style.font.caption
        elide: Text.ElideRight
      }

      MouseArea {
        id: rowMouse
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        cursorShape: Qt.PointingHandCursor
        onClicked: function(mouse) {
          // Opening a plugin rebuilds the rows and destroys this delegate:
          // keep what is needed afterwards first.
          var list = inventoryList
          var catcher = list.keyCatcher
          if (catcher) catcher.forceActiveFocus()
          if (mouse.button === Qt.RightButton) {
            var at = rowMouse.mapToItem(null, mouse.x, mouse.y)
            list.menuRequested(row.index, at.x, at.y)
          } else if (row.opens) {
            list.modelRoot.setPluginOpen(row.index)
          } else {
            list.modelRoot.selectedIndex = row.index
            list.modelRoot.touchBrowseState()
          }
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
    // The first scan shows skeleton rows instead (see below).
    if (m.scanning && m.records.length === 0)
      return { glyph: "", tone: "accent", title: "", hint: "", actions: [] }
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
    visible: recordList.count === 0 && !skeletonRows.visible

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
            tooltipText: modelData.label + " (" + modelData.keys + ")"
            text: modelData.label
            bordered: true
            foreground: inventoryList.foreground
            fontFamily: inventoryList.fontFamily
            fontSize: Style.font.caption
            Accessible.name: modelData.label
            onClicked: inventoryList.runEmptyAction(modelData.id)
          }

        }
      }
    }
  }

  // First scan: eight skeleton rows at the real row height (name bar,
  // description bar, three icon dots), pulsing until the data arrives.
  Column {
    id: skeletonRows
    anchors.left: parent.left
    anchors.right: parent.right
    anchors.top: parent.top
    visible: inventoryList.modelRoot.scanning && inventoryList.modelRoot.records.length === 0
    spacing: Style.space(2)
    SequentialAnimation on opacity {
      running: skeletonRows.visible && Style.duration(600) > 0
      loops: Animation.Infinite
      NumberAnimation { from: 1; to: 0.45; duration: Style.duration(600); easing.type: Easing.InOutSine }
      NumberAnimation { from: 0.45; to: 1; duration: Style.duration(600); easing.type: Easing.InOutSine }
    }

    Repeater {
      model: [0.42, 0.3, 0.5, 0.36, 0.28, 0.46, 0.34, 0.4]
      delegate: Item {
        required property var modelData
        width: skeletonRows.width
        height: Style.space(46)

        Rectangle {
          x: Style.space(12)
          y: Style.space(10)
          width: Style.space(7)
          height: width
          radius: width / 2
          color: Qt.alpha(inventoryList.foreground, 0.14)
        }
        Rectangle {
          x: Style.space(29)
          y: Style.space(8)
          width: (parent.width - Style.space(120)) * modelData
          height: Style.space(11)
          radius: height / 2
          color: Qt.alpha(inventoryList.foreground, 0.12)
        }
        Rectangle {
          x: Style.space(29)
          y: Style.space(26)
          width: (parent.width - Style.space(120)) * (modelData + 0.35)
          height: Style.space(8)
          radius: height / 2
          color: Qt.alpha(inventoryList.foreground, 0.08)
        }
        Row {
          anchors.right: parent.right
          anchors.rightMargin: Style.space(10)
          y: Style.space(8)
          spacing: Style.space(6)
          Repeater {
            model: 3
            delegate: Rectangle {
              width: Style.space(14)
              height: width
              radius: width / 2
              color: Qt.alpha(inventoryList.foreground, 0.12)
            }
          }
        }
      }
    }
  }
}
