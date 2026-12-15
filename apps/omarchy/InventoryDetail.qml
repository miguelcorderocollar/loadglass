import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Inspector for the selected record. It shows information only: what it
// is, which agents read it, where it came from and where it lives. Every
// action (update, add to an agent, open, copy, remove) is in the ⋯ menu at
// the top right, also on the `.` key.
Item {
  id: detail

  required property var modelRoot
  required property color foreground
  required property color background
  required property string fontFamily
  // Logo URL for a client id; the list owns the table.
  property var iconForClient: function() { return "" }
  // Gets the keyboard back when the menu closes.
  property Item keyCatcher: null

  // The selected record; the side slot shows a plugin's skill or MCP
  // server here instead (`side`), without the ⋯ menu or agent switches.
  property var record: modelRoot.selectedRecord
  property bool side: false
  // ✕ at the top right: one pane goes back to the list, the side slot to
  // the plugin.
  property bool closable: false
  signal closeRequested()
  readonly property var strings: modelRoot.strings
  readonly property string kind: record ? String(record.kind || "") : ""
  // Field labels ("Source", "Kontext") share one column.
  readonly property int labelWidth: Style.space(96)
  readonly property color warnColor: Commons.Color.flatColor("yellow", "#d6b25e")
  readonly property color mutedColor: Qt.alpha(foreground, 0.55)
  // First scan, nothing to show yet: a skeleton at the final layout.
  readonly property bool skeleton: !record && modelRoot.scanning && modelRoot.records.length === 0
  readonly property var menuItems: {
    detail.modelRoot.recordsRevision
    return detail.side ? [] : detail.modelRoot.menuItems(detail.record)
  }

  // The client the agent popover is open for ("" when closed). It lives on
  // the panel so an open popover counts as an overlay (keys go to it).
  readonly property string popoverClient: modelRoot.agentPopover
  property real popoverX: 0
  function closePopover() { detail.modelRoot.agentPopover = "" }
  onRecordChanged: {
    detail.closePopover()
    descriptionText.expanded = false
    envBlock.expanded = false
  }

  function stateTone(record) {
    if (!record) return "muted"
    switch (String(record.state || "")) {
    case "active":
    case "installed": return "ok"
    default: return "muted"
    }
  }

  // "Skill · Global · v1.4", "MCP server · stdio · Global".
  function metaLine(record) {
    if (!record) return ""
    var parts = [modelRoot.kindLabel(record.kind)]
    if (record.kind === "mcp" && record.transport !== "") parts.push(record.transport)
    if (record.kind === "plugin" && record.client !== "") parts.push(modelRoot.clientLabel(record.client))
    if (record.scope !== "")
      parts.push(record.workspace !== "" ? detail.strings.t("detail.workspace").arg(record.workspace)
        : modelRoot.scopeLabel(record.scope))
    if (record.version !== "") parts.push("v" + record.version)
    return parts.join(" · ")
  }

  // Who put it here, and from where: "You · skills CLI · owner/repo".
  // "Updated 2026-12-01 · installed 2026-11-02" from the skills lock, in
  // the language's date order; "" (no row) when the lock has no dates.
  function lockDay(value) {
    var match = /^(\d{4})-(\d{2})-(\d{2})/.exec(String(value || "").trim())
    return match ? detail.strings.t("detail.dateFormat").arg(match[1]).arg(match[2]).arg(match[3]) : ""
  }
  function updatedLine(record) {
    if (!record || record.kind !== "skill") return ""
    var installed = detail.lockDay(record.lockInstalled)
    var updated = detail.lockDay(record.lockUpdated) || installed
    if (updated === "") return ""
    return installed !== "" && installed !== updated
      ? detail.strings.t("detail.updatedInstalled").arg(updated).arg(installed) : updated
  }

  function sourceLine(record) {
    if (!record) return ""
    if (record.kind === "plugin" || record.kind === "marketplace")
      return [record.marketplaceName, record.lockSource].filter(function(part) { return part !== "" }).join(" · ")
    var parts = [modelRoot.ownerSentence(record)]
    if (record.lockSource !== "") parts.push(record.lockSource)
    return parts.filter(function(part) { return part !== "" }).join(" · ")
  }

  // Muted label, regular value; hidden when the value is empty.
  component Field: Item {
    id: fieldItem
    property string label: ""
    property string value: ""
    property color valueColor: detail.foreground
    property bool wrap: true
    property bool mono: false
    property string tooltip: ""
    width: parent ? parent.width : 0
    implicitHeight: visible ? Math.max(labelText.implicitHeight, valueText.implicitHeight) : 0
    height: implicitHeight
    visible: value !== ""

    Text {
      id: labelText
      width: detail.labelWidth
      textFormat: Text.PlainText
      text: fieldItem.label
      color: detail.mutedColor
      font.family: detail.fontFamily
      font.pixelSize: Style.font.caption
      elide: Text.ElideRight
    }

    Text {
      id: valueText
      x: detail.labelWidth + Style.space(10)
      width: fieldItem.width - x
      textFormat: Text.PlainText
      text: fieldItem.value
      color: fieldItem.valueColor
      font.family: fieldItem.mono ? "monospace" : detail.fontFamily
      font.pixelSize: Style.font.caption
      wrapMode: fieldItem.wrap ? Text.WrapAtWordBoundaryOrAnywhere : Text.NoWrap
      elide: fieldItem.wrap ? Text.ElideNone : Text.ElideMiddle

      HoverHandler { id: valueHover; enabled: fieldItem.tooltip !== "" }
      PanelToolTip {
        visible: valueHover.hovered && fieldItem.tooltip !== "" && valueText.truncated
        text: fieldItem.tooltip
      }
    }
  }

  // A labelled row whose value is any item (chips, badges, paths).
  component SlotField: Item {
    id: slotField
    property string label: ""
    default property alias content: slot.data
    width: parent ? parent.width : 0
    implicitHeight: visible ? Math.max(slotLabel.implicitHeight, slot.childrenRect.height) : 0
    height: implicitHeight

    Text {
      id: slotLabel
      width: detail.labelWidth
      y: Math.max(0, Math.min(Style.space(4), slot.childrenRect.height / 2 - implicitHeight / 2))
      textFormat: Text.PlainText
      text: slotField.label
      color: detail.mutedColor
      font.family: detail.fontFamily
      font.pixelSize: Style.font.caption
      elide: Text.ElideRight
    }
    Item {
      id: slot
      x: detail.labelWidth + Style.space(10)
      width: slotField.width - x
      height: childrenRect.height
    }
  }

  // A record name that jumps to that record when clicked.
  component LinkChip: Rectangle {
    id: chip
    property var target: null
    property string prefix: ""
    implicitWidth: chipText.implicitWidth + Style.space(16)
    implicitHeight: chipText.implicitHeight + Style.space(8)
    radius: Style.space(4)
    color: chipMouse.containsMouse ? Qt.alpha(Commons.Color.accent, 0.18) : Qt.alpha(detail.foreground, 0.06)
    border.width: 1
    border.color: chipMouse.containsMouse ? Commons.Color.accent : Qt.alpha(detail.foreground, 0.14)
    Accessible.role: Accessible.Link
    Accessible.name: chip.target ? detail.strings.t("a11y.show").arg(chip.target.name) : ""

    Text {
      id: chipText
      anchors.centerIn: parent
      textFormat: Text.PlainText
      text: chip.target ? chip.prefix + chip.target.name : ""
      color: chipMouse.containsMouse ? Commons.Color.accent : detail.foreground
      opacity: chip.target && chip.target.state === "inactive" ? 0.55 : 1
      font.family: detail.fontFamily
      font.pixelSize: Style.font.caption
    }

    MouseArea {
      id: chipMouse
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onClicked: detail.modelRoot.reveal(chip.target)
    }
  }

  // A quiet key chip (env, header and query names; values never shown).
  component KeyChip: Rectangle {
    id: keyChip
    property string text: ""
    implicitWidth: keyChipText.implicitWidth + Style.space(12)
    implicitHeight: keyChipText.implicitHeight + Style.space(6)
    radius: Style.space(4)
    color: Qt.alpha(detail.foreground, 0.06)
    border.width: 1
    border.color: Qt.alpha(detail.foreground, 0.12)
    Text {
      id: keyChipText
      anchors.centerIn: parent
      textFormat: Text.PlainText
      text: keyChip.text
      color: detail.foreground
      opacity: 0.85
      font.family: "monospace"
      font.pixelSize: Style.font.caption
    }
  }

  // A path that copies itself when clicked.
  component PathLine: Text {
    id: pathLine
    property string path: ""
    property string prefix: ""
    property string suffix: ""
    width: parent ? parent.width : 0
    textFormat: Text.PlainText
    text: pathLine.prefix + detail.modelRoot.shortPath(pathLine.path) + pathLine.suffix
    color: pathMouse.containsMouse ? Commons.Color.accent : detail.foreground
    opacity: pathMouse.containsMouse ? 1 : 0.8
    font.family: detail.fontFamily
    font.pixelSize: Style.font.caption
    wrapMode: Text.WrapAnywhere
    Accessible.role: Accessible.Button
    Accessible.name: detail.strings.t("detail.clickToCopy") + ": " + text

    MouseArea {
      id: pathMouse
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onClicked: detail.modelRoot.copyText(pathLine.path, detail.strings.t("action.copiedPath"))
    }
    PanelToolTip {
      visible: pathMouse.containsMouse
      text: detail.strings.t("detail.clickToCopy")
    }
  }

  // Placeholder when nothing is selected.
  Text {
    anchors.centerIn: parent
    visible: !detail.record && !detail.skeleton && detail.modelRoot.visibleRecords.length > 0
    textFormat: Text.PlainText
    text: detail.strings.t("detail.selectPrompt")
    color: detail.foreground
    opacity: 0.45
    width: Math.min(parent.width - Style.space(40), Style.space(300))
    horizontalAlignment: Text.AlignHCenter
    wrapMode: Text.WordWrap
    font.family: detail.fontFamily
    font.pixelSize: Style.font.caption
  }

  // Skeleton at the final size while the first scan runs: a title bar and
  // three lines, pulsing (no motion when animations are off).
  Column {
    id: skeletonColumn
    visible: detail.skeleton
    width: parent.width - Style.space(12)
    spacing: Style.space(12)
    SequentialAnimation on opacity {
      running: skeletonColumn.visible && Style.duration(600) > 0
      loops: Animation.Infinite
      NumberAnimation { from: 1; to: 0.45; duration: Style.duration(600); easing.type: Easing.InOutSine }
      NumberAnimation { from: 0.45; to: 1; duration: Style.duration(600); easing.type: Easing.InOutSine }
    }
    Repeater {
      model: [0.45, 0.3, 0.9, 0.75, 0.6]
      delegate: Rectangle {
        required property var modelData
        required property int index
        width: skeletonColumn.width * modelData
        height: index === 0 ? Style.space(18) : Style.space(10)
        radius: height / 2
        color: Qt.alpha(detail.foreground, 0.1)
      }
    }
  }

  // Title block, fixed above the scrolling body: name and ⋯, then the
  // kind line and the state badge.
  Item {
    id: titleBlock
    visible: !!detail.record
    width: parent.width - Style.space(12)
    height: visible ? titleColumn.implicitHeight : 0

    Column {
      id: titleColumn
      width: parent.width
      spacing: Style.space(4)

      Item {
        width: parent.width
        height: Math.max(nameText.implicitHeight, menuButton.height)

        Text {
          id: nameText
          width: parent.width - titleButtons.width - Style.space(8)
          anchors.verticalCenter: parent.verticalCenter
          textFormat: Text.PlainText
          text: detail.record ? detail.record.name : ""
          color: detail.foreground
          font.family: detail.fontFamily
          font.pixelSize: Style.font.subtitle
          font.bold: true
          wrapMode: Text.WrapAtWordBoundaryOrAnywhere
          maximumLineCount: 2
          elide: Text.ElideRight
        }

        Row {
          id: titleButtons
          anchors.right: parent.right
          anchors.verticalCenter: parent.verticalCenter
          spacing: Style.space(6)

        // The one actions button.
        Rectangle {
          id: menuButton
          anchors.verticalCenter: parent.verticalCenter
          visible: detail.menuItems.length > 0
          width: Style.space(30)
          height: Style.space(26)
          radius: Style.cornerRadius
          color: detail.modelRoot.actionsMenuOpen && !detail.modelRoot.actionsMenuAt ? Qt.alpha(Commons.Color.accent, 0.18)
            : menuMouse.containsMouse ? Qt.alpha(detail.foreground, 0.08) : "transparent"
          border.width: 1
          border.color: detail.modelRoot.actionsMenuOpen && !detail.modelRoot.actionsMenuAt ? Commons.Color.accent : Qt.alpha(detail.foreground, 0.18)
          Behavior on color { ColorAnimation { duration: Style.duration(120); easing.type: Easing.OutCubic } }

          Text {
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: "⋯"
            color: detail.foreground
            font.family: detail.fontFamily
            font.pixelSize: Style.font.subtitle
            font.bold: true
          }
          MouseArea {
            id: menuMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: detail.modelRoot.actionsMenuOpen ? detail.modelRoot.actionsMenuOpen = false
              : detail.modelRoot.openActionsMenu()
          }
          PanelToolTip {
            visible: menuMouse.containsMouse && !detail.modelRoot.actionsMenuOpen
            text: detail.strings.t("menu.tooltip") + " (.)"
          }
          Accessible.role: Accessible.ButtonMenu
          Accessible.name: detail.strings.t("menu.tooltip")
        }

        // Back: to the list (one pane) or to the plugin (side slot).
        Rectangle {
          id: closeButton
          anchors.verticalCenter: parent.verticalCenter
          visible: detail.closable
          width: Style.space(30)
          height: Style.space(26)
          radius: Style.cornerRadius
          color: closeMouse.containsMouse ? Qt.alpha(detail.foreground, 0.08) : "transparent"
          border.width: 1
          border.color: Qt.alpha(detail.foreground, 0.18)
          GlyphIcon {
            anchors.centerIn: parent
            glyph: "\u{F0156}" // md-close
            size: Style.space(12)
            color: detail.foreground
            fontFamily: detail.fontFamily
          }
          MouseArea {
            id: closeMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: detail.closeRequested()
          }
          PanelToolTip { visible: closeMouse.containsMouse; text: detail.strings.t("hint.back") + " (Esc)" }
          Accessible.role: Accessible.Button
          Accessible.name: detail.strings.t("hint.back")
        }
        }
      }

      Item {
        width: parent.width
        height: Math.max(metaText.implicitHeight, stateBadge.visible ? stateBadge.height : 0)

        Text {
          id: metaText
          width: parent.width - (stateBadge.visible ? stateBadge.width + Style.space(8) : 0)
          anchors.verticalCenter: parent.verticalCenter
          textFormat: Text.PlainText
          text: detail.metaLine(detail.record)
          color: detail.mutedColor
          font.family: detail.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
        }

        Badge {
          id: stateBadge
          anchors.right: parent.right
          anchors.verticalCenter: parent.verticalCenter
          visible: detail.record && ["diagnostic", "marketplace"].indexOf(detail.kind) < 0 && text !== ""
          text: detail.record ? detail.modelRoot.stateLabel(detail.record.state) : ""
          tone: detail.stateTone(detail.record)
          glyph: tone === "ok" ? "●" : "○"
          foreground: detail.foreground
          fontFamily: detail.fontFamily
        }

        // Issues show their severity instead of a state.
        Badge {
          anchors.right: parent.right
          anchors.verticalCenter: parent.verticalCenter
          visible: detail.kind === "diagnostic"
          text: detail.record ? (detail.record.status === "error" ? detail.strings.t("badge.error")
            : detail.record.status === "warning" ? detail.strings.t("badge.warning") : detail.record.status) : ""
          tone: detail.record && detail.record.status === "error" ? "danger" : "warn"
          foreground: detail.foreground
          fontFamily: detail.fontFamily
        }
      }

      // A newer version upstream, from the last update check, with the
      // same dry-run-first update as the ⋯ menu.
      Row {
        visible: detail.modelRoot.hasSkillUpdate(detail.record)
        spacing: Style.space(6)

        Badge {
          anchors.verticalCenter: parent.verticalCenter
          text: detail.strings.t("updates.detail")
          tone: "accent"
          glyph: "↑"
          foreground: detail.foreground
          fontFamily: detail.fontFamily
        }
        Button {
          anchors.verticalCenter: parent.verticalCenter
          text: detail.strings.t("manage.update")
          bordered: true
          enabled: !detail.modelRoot.manageRunning
          foreground: detail.foreground
          fontFamily: detail.fontFamily
          fontSize: Style.font.caption
          tooltipText: detail.strings.t("manage.asksFirst").arg(detail.strings.t("manage.update"))
          onClicked: detail.modelRoot.updateSkill(detail.record)
        }
      }

      // Warnings sit under the title, only when they apply.
      Badge {
        visible: !!detail.record && detail.record.hasSecretRisk
        text: detail.strings.t("detail.secretInConfig")
        tone: "warn"
        foreground: detail.foreground
        fontFamily: detail.fontFamily
        HoverHandler { id: secretHover }
        PanelToolTip { visible: secretHover.hovered; text: detail.strings.t("detail.secretWarning") }
      }

      // Read a skill's files; in the side slot, also jump to its own row.
      Row {
        visible: detail.modelRoot.canRead(detail.record) || (detail.side && !!detail.record)
        spacing: Style.space(6)
        topPadding: Style.space(4)

        Button {
          id: readButton
          visible: detail.modelRoot.canRead(detail.record)
          text: detail.strings.t("reader.read")
          bordered: true
          selected: detail.modelRoot.readerOpen
          foreground: detail.foreground
          fontFamily: detail.fontFamily
          fontSize: Style.font.caption
          tooltipText: detail.strings.t("reader.readTooltip") + (detail.side ? "" : " (Space)")
          onClicked: detail.modelRoot.openReader(detail.record)
        }
        Button {
          id: showButton
          visible: detail.side && !!detail.record
          text: detail.strings.t("side.showInList")
          bordered: true
          foreground: detail.foreground
          fontFamily: detail.fontFamily
          fontSize: Style.font.caption
          tooltipText: detail.strings.t("side.showInListTooltip")
          onClicked: detail.modelRoot.reveal(detail.record)
        }
      }
    }
  }

  Flickable {
    id: flick
    anchors.top: titleBlock.bottom
    anchors.topMargin: Style.space(12)
    anchors.left: parent.left
    anchors.right: parent.right
    anchors.bottom: parent.bottom
    visible: !!detail.record
    clip: true
    contentWidth: width
    contentHeight: content.implicitHeight + Style.space(8)
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {
      policy: flick.contentHeight > flick.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
    }

    Column {
      id: content
      width: flick.width - Style.space(12)
      spacing: Style.space(14)

      // Description: two lines, then "More".
      Column {
        width: parent.width
        spacing: Style.space(2)
        visible: descriptionText.text !== ""

        Text {
          id: descriptionText
          property bool expanded: false
          width: parent.width
          textFormat: Text.PlainText
          text: detail.record ? String(detail.kind === "mcp" ? "" : detail.kind === "diagnostic"
            ? detail.record.summary || "" : detail.record.summary || "").replace(/\s+/g, " ").trim() : ""
          color: detail.foreground
          opacity: 0.85
          font.family: detail.fontFamily
          font.pixelSize: Style.font.bodySmall
          wrapMode: Text.WordWrap
          lineHeight: 1.15
          maximumLineCount: expanded ? 1000 : 2
          elide: Text.ElideRight
        }
        Text {
          visible: descriptionText.truncated || descriptionText.expanded
          textFormat: Text.PlainText
          text: descriptionText.expanded ? detail.strings.t("detail.less") : detail.strings.t("detail.more")
          color: Commons.Color.accent
          font.family: detail.fontFamily
          font.pixelSize: Style.font.caption
          font.underline: moreMouse.containsMouse
          MouseArea {
            id: moreMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: descriptionText.expanded = !descriptionText.expanded
          }
        }
      }

      // The agents that read it, as icons; faded when it is off there.
      // `+` adds it to another agent.
      Column {
        id: agentsBlock
        readonly property var readers: {
          detail.modelRoot.recordsRevision
          return detail.modelRoot.readersOf(detail.record)
        }
        readonly property var all: readers.installed.concat(readers.absent)
        readonly property bool canLink: {
          detail.modelRoot.recordsRevision
          return detail.modelRoot.linkTargets(detail.record).length > 0 && !detail.modelRoot.manageRunning
        }
        readonly property var offClients: {
          detail.modelRoot.recordsRevision
          return readers.installed.filter(function(client) { return detail.modelRoot.offFor(detail.record, client) })
        }
        width: parent.width
        spacing: Style.space(2)
        visible: detail.kind !== "diagnostic" && (all.length > 0 || canLink)

        Row {
          id: agentRow
          spacing: Style.space(8)
          // Icons start at the text edge; the hit target is larger.
          x: -Style.space(6)

          Repeater {
            model: agentsBlock.all
            delegate: AgentIcon {
              required property var modelData
              required property int index
              readonly property bool absent: index >= agentsBlock.readers.installed.length
              clientId: String(modelData)
              iconForClient: detail.iconForClient
              foreground: detail.foreground
              fontFamily: detail.fontFamily
              label: absent ? detail.strings.t("detail.clientNotInstalled").arg(detail.modelRoot.clientLabel(modelData))
                : detail.modelRoot.clientLabel(modelData)
              offWord: detail.strings.t("detail.offWord")
              off: absent || detail.modelRoot.offFor(detail.record, clientId)
              selected: !detail.side && detail.popoverClient === clientId
              clickable: !detail.side
              onClicked: {
                detail.popoverX = agentRow.x + x
                detail.modelRoot.agentPopover = detail.popoverClient === clientId ? "" : clientId
              }
            }
          }

          // Add to another agent.
          Item {
            visible: agentsBlock.canLink && !detail.side
            width: Style.space(32)
            height: Style.space(32)
            Rectangle {
              anchors.centerIn: parent
              width: Style.space(24)
              height: width
              radius: width / 2
              color: plusMouse.containsMouse ? Qt.alpha(Commons.Color.accent, 0.16) : "transparent"
              border.width: 1
              border.color: plusMouse.containsMouse ? Commons.Color.accent : Qt.alpha(detail.foreground, 0.3)
              Text {
                anchors.centerIn: parent
                textFormat: Text.PlainText
                text: "+"
                color: plusMouse.containsMouse ? Commons.Color.accent : detail.foreground
                font.family: detail.fontFamily
                font.pixelSize: Style.font.body
              }
            }
            MouseArea {
              id: plusMouse
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: detail.modelRoot.agentSheetMode = "link"
            }
            PanelToolTip { visible: plusMouse.containsMouse; text: detail.strings.t("menu.addToAgent") }
            Accessible.role: Accessible.Button
            Accessible.name: detail.strings.t("menu.addToAgent")
          }
        }

        Text {
          visible: agentsBlock.offClients.length > 0
          textFormat: Text.PlainText
          text: detail.strings.t("detail.offIn").arg(agentsBlock.offClients.map(function(client) {
            return detail.modelRoot.clientLabel(client)
          }).join(", "))
          color: detail.mutedColor
          font.family: detail.fontFamily
          font.pixelSize: Style.font.caption
        }

        // What the chosen client loads, when the client filter resolves it.
        Text {
          visible: detail.modelRoot.effectiveActive && !!detail.record
          textFormat: Text.PlainText
          text: detail.record && detail.modelRoot.effectiveActive
            ? detail.modelRoot.effectiveOf(detail.record).reason.replace(/^effective/, detail.strings.t("detail.loaded"))
              || detail.strings.t("detail.notRead") : ""
          color: detail.record && detail.modelRoot.effectiveOf(detail.record).status === "effective"
            ? Commons.Color.accent : detail.mutedColor
          font.family: detail.fontFamily
          font.pixelSize: Style.font.caption
          width: parent.width
          wrapMode: Text.WordWrap
        }
      }

      // Plugin: what it brings, as a list in two sections. It scrolls past
      // its height; an entry opens in the side slot (→ then ↑↓ and Enter
      // from the keys). What has no entry of its own sits under it.
      Column {
        id: contentsBlock
        readonly property var children_: detail.kind === "plugin" ? detail.modelRoot.pluginChildren(detail.record) : []
        // [{ header } | { record, index }]
        readonly property var rows: {
          var rows = []
          var skills = children_.filter(function(child) { return child.kind === "skill" })
          var mcps = children_.filter(function(child) { return child.kind === "mcp" })
          if (skills.length > 0) rows.push({ header: detail.strings.t("kind.tab.skill"), count: skills.length })
          for (var i = 0; i < skills.length; i++) rows.push({ record: skills[i], index: i })
          if (mcps.length > 0) rows.push({ header: detail.strings.t("detail.contentsMcps"), count: mcps.length })
          for (var j = 0; j < mcps.length; j++) rows.push({ record: mcps[j], index: skills.length + j })
          return rows
        }
        readonly property var extras: detail.kind === "plugin" ? detail.modelRoot.pluginExtras(detail.record) : []
        width: parent.width
        spacing: Style.space(6)
        visible: detail.kind === "plugin" && !detail.side

        Text {
          textFormat: Text.PlainText
          text: detail.strings.t("detail.contents")
          color: detail.mutedColor
          font.family: detail.fontFamily
          font.pixelSize: Style.font.caption
        }

        Text {
          width: parent.width
          visible: contentsBlock.children_.length === 0 && contentsBlock.extras.length === 0
          textFormat: Text.PlainText
          text: detail.strings.t("detail.contentsEmpty")
          color: detail.foreground
          opacity: 0.7
          font.family: detail.fontFamily
          font.pixelSize: Style.font.caption
          wrapMode: Text.WordWrap
        }

        Rectangle {
          visible: contentsBlock.rows.length > 0
          width: parent.width
          height: Math.min(contentsList.contentHeight + Style.space(8), Style.space(264))
          radius: Style.cornerRadius
          color: "transparent"
          border.width: 1
          border.color: Qt.alpha(detail.foreground, 0.12)

          ListView {
            id: contentsList
            anchors.fill: parent
            anchors.margins: Style.space(4)
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: contentsBlock.rows
            ScrollBar.vertical: ScrollBar { policy: contentsList.contentHeight > contentsList.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }

            // The keyboard cursor stays in view.
            readonly property int cursorRow: {
              var at = detail.modelRoot.contentsIndex
              for (var i = 0; i < contentsBlock.rows.length; i++)
                if (contentsBlock.rows[i].record && contentsBlock.rows[i].index === at) return i
              return -1
            }
            onCursorRowChanged: if (cursorRow >= 0) positionViewAtIndex(cursorRow, ListView.Contain)

            delegate: Item {
              id: entry
              required property var modelData
              required property int index
              readonly property var target: modelData.record || null
              readonly property bool cursor: !!target && detail.modelRoot.contentsIndex === modelData.index
              readonly property bool open: !!target && !!detail.modelRoot.sideRecord
                && detail.modelRoot.sideRecord.kind === target.kind && detail.modelRoot.sideRecord.id === target.id
              width: contentsList.width - (contentsList.ScrollBar.vertical.visible ? Style.space(8) : 0)
              height: target ? Style.space(28) : Style.space(24)

              // Section header, aligned with the entries' icons.
              Text {
                visible: !entry.target
                x: Style.space(8)
                anchors.bottom: parent.bottom
                anchors.bottomMargin: Style.space(3)
                textFormat: Text.PlainText
                text: entry.modelData.header ? entry.modelData.header.toUpperCase() + "  " + Commons.I18n.formatNumber(entry.modelData.count) : ""
                color: detail.foreground
                opacity: 0.5
                font.family: detail.fontFamily
                font.pixelSize: Style.font.caption
                font.bold: true
                font.letterSpacing: 0.6
              }

              Rectangle {
                visible: !!entry.target
                anchors.fill: parent
                radius: Style.cornerRadius
                color: entry.open || entry.cursor ? Qt.alpha(Commons.Color.accent, 0.16)
                  : entryMouse.containsMouse ? Qt.alpha(detail.foreground, 0.07) : "transparent"
                border.width: entry.cursor ? 1 : 0
                border.color: Qt.alpha(Commons.Color.accent, 0.5)
              }
              GlyphIcon {
                id: entryIcon
                visible: !!entry.target
                x: Style.space(8)
                anchors.verticalCenter: parent.verticalCenter
                glyph: entry.target && entry.target.kind === "mcp" ? "\u{F06A5}" : "\u{F05DA}"
                size: Style.space(12)
                color: detail.foreground
                opacity: 0.6
                fontFamily: detail.fontFamily
              }
              Text {
                visible: !!entry.target
                anchors.left: entryIcon.right
                anchors.leftMargin: Style.space(8)
                anchors.right: entryChevron.left
                anchors.rightMargin: Style.space(8)
                anchors.verticalCenter: parent.verticalCenter
                textFormat: Text.PlainText
                text: entry.target ? entry.target.name : ""
                color: detail.foreground
                opacity: entry.target && entry.target.state === "inactive" ? 0.55 : 1
                font.family: detail.fontFamily
                font.pixelSize: Style.font.caption
                font.bold: entry.open
                elide: Text.ElideRight
              }
              GlyphIcon {
                id: entryChevron
                visible: !!entry.target
                anchors.right: parent.right
                anchors.rightMargin: Style.space(8)
                anchors.verticalCenter: parent.verticalCenter
                glyph: "\u{F0142}" // md-chevron-right
                size: Style.space(10)
                color: detail.foreground
                opacity: entry.open || entryMouse.containsMouse ? 0.8 : 0.3
                fontFamily: detail.fontFamily
              }
              MouseArea {
                id: entryMouse
                anchors.fill: parent
                enabled: !!entry.target
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: {
                  if (detail.keyCatcher) detail.keyCatcher.forceActiveFocus()
                  detail.modelRoot.openSide(entry.target)
                }
              }
              Accessible.role: entry.target ? Accessible.ListItem : Accessible.StaticText
              Accessible.name: entry.target ? entry.target.name : String(entry.modelData.header || "")
              Accessible.selected: entry.open
            }
          }
        }

        Text {
          width: parent.width
          visible: contentsBlock.extras.length > 0
          textFormat: Text.PlainText
          text: contentsBlock.extras.join(" · ")
          color: detail.foreground
          opacity: 0.7
          font.family: detail.fontFamily
          font.pixelSize: Style.font.caption
          wrapMode: Text.WordWrap
        }
        // Formats the manifest also fits; not agents that load it.
        Text {
          readonly property var formats: detail.record && detail.record.formatClients ? detail.record.formatClients : []
          width: parent.width
          visible: formats.length > 0
          textFormat: Text.PlainText
          text: detail.strings.t("detail.formatAlsoWorks")
            .arg(formats.map(function(client) { return detail.modelRoot.clientLabel(client) }).join(", "))
          color: detail.foreground
          opacity: 0.55
          font.family: detail.fontFamily
          font.pixelSize: Style.font.caption
          wrapMode: Text.WordWrap
        }
      }

      // Facts, only those with a value.
      Column {
        id: facts
        width: parent.width
        spacing: Style.space(8)

        // MCP: the command or URL, one line.
        Field {
          label: detail.strings.t("detail.endpoint")
          value: detail.kind === "mcp" ? detail.modelRoot.shortPath(String(detail.record.endpoint || "")) : ""
          tooltip: detail.kind === "mcp" ? String(detail.record.endpoint || "") : ""
          wrap: false
          mono: true
        }

        // MCP: env / header / query key names. More than four collapse.
        SlotField {
          id: envBlock
          property bool expanded: false
          readonly property var keys: detail.kind === "mcp" && detail.record.environmentKeys
            ? Array.prototype.slice.call(detail.record.environmentKeys) : []
          label: detail.strings.t("detail.envKeys")
          visible: keys.length > 0

          Flow {
            width: parent.width
            spacing: Style.space(6)
            Repeater {
              model: envBlock.keys.length > 4 && !envBlock.expanded ? [] : envBlock.keys
              delegate: KeyChip { required property var modelData; text: String(modelData) }
            }
            Text {
              visible: envBlock.keys.length > 4
              height: Style.space(22)
              verticalAlignment: Text.AlignVCenter
              textFormat: Text.PlainText
              text: envBlock.expanded ? detail.strings.t("detail.less")
                : detail.strings.tn("detail.envKeyCount", envBlock.keys.length)
                  .arg(Commons.I18n.formatNumber(envBlock.keys.length)) + " ▸"
              color: Commons.Color.accent
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
              font.underline: envMouse.containsMouse
              MouseArea {
                id: envMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: envBlock.expanded = !envBlock.expanded
              }
            }
          }
        }

        Field {
          label: detail.strings.t("detail.source")
          value: detail.kind === "diagnostic" ? "" : detail.sourceLine(detail.record)
        }

        Field {
          label: detail.strings.t("detail.updated")
          value: detail.updatedLine(detail.record)
        }

        // A plugin's skill or MCP server links back to its plugin.
        SlotField {
          id: partOf
          readonly property var plugin: detail.modelRoot.pluginOf(detail.record)
          label: detail.strings.t("detail.partOf")
          visible: !!plugin && !detail.side
          LinkChip { target: partOf.plugin; prefix: "\u{F0431} " }
        }

        Field {
          // Estimate: name + description stay in context; the body loads on use.
          label: detail.strings.t("detail.context")
          value: detail.kind === "skill" && detail.record.alwaysOnTokens >= 0
            ? detail.strings.t("detail.contextValue").arg(detail.modelRoot.tokenCount(detail.record.alwaysOnTokens))
              .arg(detail.modelRoot.tokenCount(detail.record.fullTokens))
            : ""
        }

        // Copies, only when there is more than one.
        SlotField {
          label: detail.strings.t("detail.copies")
          visible: detail.kind === "skill" && detail.record.copyCount > 1
          Badge {
            id: copiesBadge
            readonly property bool canKeep: {
              detail.modelRoot.recordsRevision
              return detail.modelRoot.keepableCopies(detail.record).length > 0 && !detail.modelRoot.manageRunning
            }
            text: detail.record && detail.record.copyCount > 1
              ? detail.strings.tn(detail.record.drift === "none" ? "detail.copiesSame" : "detail.copiesDiffer",
                  detail.record.copyCount).arg(Commons.I18n.formatNumber(detail.record.copyCount)) : ""
            tone: detail.record && detail.record.drift !== "none" ? "warn" : "muted"
            glyph: tone === "warn" ? "⚠" : ""
            foreground: detail.foreground
            fontFamily: detail.fontFamily
            // Lists the copies, each with Keep this one.
            MouseArea {
              id: copiesMouse
              anchors.fill: parent
              enabled: copiesBadge.canKeep
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: detail.modelRoot.agentSheetMode = "keep"
            }
            PanelToolTip { visible: copiesMouse.containsMouse; text: detail.strings.t("menu.keepCopy") }
          }
        }

        // Issue: the fix, in full.
        Field {
          label: detail.strings.t("detail.fix")
          value: detail.kind === "diagnostic" ? String(detail.record.recovery || "") : ""
        }

        // Where it lives. Every path copies on click; a linked record lists
        // the source first, then the links to it.
        SlotField {
          id: locationField
          readonly property bool linked: !!detail.record && detail.record.locations.length > 1
            && detail.record.duplicateKind !== "copy"
          readonly property var ordered: {
            if (!detail.record || detail.record.path === "") return []
            var list = detail.record.locations.length > 0 ? detail.record.locations.slice()
              : [{ path: detail.kind === "mcp" && detail.record.configPath !== "" ? detail.record.configPath
                  : detail.record.path, isSymlink: detail.record.isSymlink }]
            list.sort(function(left, right) { return (left.isSymlink ? 1 : 0) - (right.isSymlink ? 1 : 0) })
            return list
          }
          label: detail.strings.t("detail.location")
          visible: ordered.length > 0

          Column {
            width: parent.width
            spacing: Style.space(4)
            Repeater {
              model: locationField.ordered
              delegate: PathLine {
                required property var modelData
                path: modelData.path
                prefix: modelData.isSymlink === true && locationField.linked ? "↳ " : ""
                suffix: modelData.isSymlink === true ? "  · " + detail.strings.t("detail.link") : ""
              }
            }
            PathLine {
              visible: !!detail.record && detail.record.canonicalPath !== ""
                && detail.record.canonicalPath !== detail.record.path && detail.record.locations.length <= 1
              path: detail.record ? detail.record.canonicalPath : ""
              prefix: "→ "
            }
          }
        }
      }
    }
  }

  // Agent popover: the agent, whether the item is on there, and why it
  // reads it. Closes on Esc, a click anywhere else, or another record.
  Rectangle {
    id: popover
    z: 30
    visible: detail.popoverClient !== "" && !!detail.record
    onVisibleChanged: {
      if (visible) Qt.callLater(function() { popover.forceActiveFocus() })
      else if (detail.keyCatcher) detail.keyCatcher.forceActiveFocus()
    }
    Keys.onPressed: function(event) {
      if (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab) return
      if (event.key === Qt.Key_Escape) detail.closePopover()
      // The popover stays in charge of the keyboard until it closes.
      event.accepted = true
    }
    readonly property bool absent: agentsBlock.readers.absent.indexOf(detail.popoverClient) >= 0
    readonly property bool isOff: detail.modelRoot.offFor(detail.record, detail.popoverClient)
    // Its per-agent switch, when the agent documents one (or null).
    readonly property var toggle: {
      detail.modelRoot.recordsRevision
      return popover.visible && !popover.absent ? detail.modelRoot.readerSwitch(detail.record, detail.popoverClient) : null
    }
    readonly property bool busy: !!popover.toggle && detail.modelRoot.manageRunning
      && detail.modelRoot.switchRunning === detail.modelRoot.switchKey(detail.record, detail.popoverClient)
    x: Math.max(0, Math.min(detail.width - width - Style.space(12), detail.popoverX))
    y: flick.y + agentsBlock.y - flick.contentY + agentRow.height + Style.space(4)
    width: Math.min(Style.space(300), detail.width - Style.space(12))
    height: popoverColumn.implicitHeight + Style.space(20)
    radius: Style.cornerRadius
    color: Qt.rgba(detail.background.r, detail.background.g, detail.background.b, 1)
    border.width: 1
    border.color: Qt.alpha(detail.foreground, 0.25)

    MouseArea { anchors.fill: parent }

    // A click anywhere else closes it (and is not passed on).
    MouseArea {
      parent: popover.visible ? (detail.Window.contentItem || detail) : popover
      anchors.fill: parent
      z: 29
      enabled: popover.visible
      visible: popover.visible
      onPressed: function(mouse) {
        // This layer sits above the whole window, the popover included:
        // a press inside the popover goes on to it.
        var inside = popover.mapFromItem(parent, mouse.x, mouse.y)
        if (popover.contains(inside)) { mouse.accepted = false; return }
        detail.closePopover()
        mouse.accepted = true
      }
    }

    Column {
      id: popoverColumn
      x: Style.space(10)
      y: Style.space(10)
      width: parent.width - Style.space(20)
      spacing: Style.space(6)

      Row {
        spacing: Style.space(8)
        Text {
          anchors.verticalCenter: parent.verticalCenter
          textFormat: Text.PlainText
          text: detail.modelRoot.clientLabel(detail.popoverClient)
          color: detail.foreground
          font.family: detail.fontFamily
          font.pixelSize: Style.font.bodySmall
          font.bold: true
        }
        Badge {
          anchors.verticalCenter: parent.verticalCenter
          text: popover.absent ? detail.strings.t("detail.notInstalled")
            : popover.isOff ? detail.strings.t("settings.off") : detail.strings.t("settings.on")
          tone: popover.absent || popover.isOff ? "muted" : "ok"
          glyph: ""
          foreground: detail.foreground
          fontFamily: detail.fontFamily
        }
        // Flip it for this agent only; the terminal shows the plan first.
        Button {
          anchors.verticalCenter: parent.verticalCenter
          visible: !!popover.toggle && popover.toggle.switchable === true
          text: popover.busy ? detail.modelRoot.actionSpinner + " " + detail.strings.t("manage.waiting")
            : popover.isOff ? detail.strings.t("agents.turnOn") : detail.strings.t("agents.turnOff")
          bordered: true
          foreground: detail.foreground
          fontFamily: detail.fontFamily
          fontSize: Style.font.caption
          enabled: !detail.modelRoot.manageRunning
          focusable: true
          tooltipText: detail.strings.t("manage.asksFirst").arg(detail.strings.t(popover.isOff ? "detail.switchOn"
            : "detail.switchOff").arg(detail.modelRoot.clientLabel(detail.popoverClient)))
          onClicked: detail.modelRoot.toggleReader(detail.record, detail.popoverClient)
        }
      }
      Text {
        width: parent.width
        visible: text !== ""
        textFormat: Text.PlainText
        text: !detail.record ? "" : popover.absent ? detail.strings.t("detail.placedForAbsent")
          : popover.toggle && popover.toggle.viaPlugin ? detail.strings.t("detail.switchPluginOff")
          : detail.record.client === "shared" && detail.record.kind === "skill"
            ? detail.strings.t("detail.readsVia").arg(detail.strings.t("detail.sharedFolder"))
          : ""
        color: detail.mutedColor
        font.family: detail.fontFamily
        font.pixelSize: Style.font.caption
        wrapMode: Text.WordWrap
      }
    }
  }

  // The ⋯ menu, under its button.
  ActionsMenu {
    id: actionsMenu
    z: 40
    x: titleBlock.width - width
    y: titleBlock.y + Style.space(32)
    modelRoot: detail.modelRoot
    items: detail.menuItems
    foreground: detail.foreground
    background: detail.background
    fontFamily: detail.fontFamily
    keyCatcher: detail.keyCatcher
  }
}
