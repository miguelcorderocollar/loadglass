import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Inspector for the selected record. Ordered by the questions people ask:
// what is it, who put it here, is it on, how do I turn it off, and where
// does it live.
Item {
  id: detail

  required property var modelRoot
  required property color foreground
  required property color background
  required property string fontFamily
  // Logo URL for a client id; the list owns the table.
  property var iconForClient: function() { return "" }

  readonly property var record: modelRoot.selectedRecord
  readonly property var strings: modelRoot.strings
  // Field labels ("Installed by", "Se puede desactivar") share one column.
  readonly property int labelWidth: Style.space(132)
  readonly property color warnColor: Commons.Color.flatColor("yellow", "#d6b25e")
  // Manual steps for plugin actions the agent has no command for, or null.
  readonly property var pluginSteps: {
    detail.modelRoot.recordsRevision
    return detail.modelRoot.pluginSteps(detail.record)
  }

  function stateColor(state) {
    switch (String(state || "")) {
    // Off is grey whether you turned it off or nothing loads it; amber is
    // kept for warnings.
    case "disabled": return Qt.rgba(foreground.r, foreground.g, foreground.b, 0.7)
    case "inactive": return Qt.rgba(foreground.r, foreground.g, foreground.b, 0.5)
    default: return Commons.Color.accent
    }
  }

  function metaLine(record) {
    if (!record) return ""
    var parts = [modelRoot.kindLabel(record.kind)]
    if (record.version !== "") parts.push("v" + record.version)
    if (record.scope !== "" && record.scope !== "global")
      parts.push(record.workspace !== "" ? detail.strings.t("detail.workspace").arg(record.workspace)
        : modelRoot.scopeLabel(record.scope))
    if (record.kind === "mcp" && record.transport !== "") parts.push(record.transport)
    return parts.join("  ·  ")
  }

  component SectionLabel: Text {
    textFormat: Text.PlainText
    color: detail.foreground
    opacity: 0.5
    font.family: detail.fontFamily
    font.pixelSize: Style.font.caption
    font.bold: true
    font.letterSpacing: 0.6
  }

  component Field: Item {
    id: fieldItem
    property string label: ""
    property string value: ""
    property color valueColor: detail.foreground
    property bool wrap: true
    property bool mono: false
    width: parent ? parent.width : 0
    implicitHeight: visible ? Math.max(labelText.implicitHeight, valueText.implicitHeight) : 0
    height: implicitHeight
    visible: value !== ""

    Text {
      id: labelText
      width: detail.labelWidth
      textFormat: Text.PlainText
      text: fieldItem.label
      color: detail.foreground
      opacity: 0.5
      font.family: detail.fontFamily
      font.pixelSize: Style.font.caption
      elide: Text.ElideRight
    }

    Text {
      id: valueText
      x: labelText.width + Style.space(10)
      width: fieldItem.width - x
      textFormat: Text.PlainText
      text: fieldItem.value
      color: fieldItem.valueColor
      font.family: detail.fontFamily
      font.pixelSize: Style.font.caption
      wrapMode: fieldItem.wrap ? Text.WrapAtWordBoundaryOrAnywhere : Text.NoWrap
      elide: fieldItem.wrap ? Text.ElideNone : Text.ElideMiddle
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

  // Placeholder when nothing is selected.
  Text {
    anchors.centerIn: parent
    visible: !detail.record && detail.modelRoot.visibleRecords.length > 0
    textFormat: Text.PlainText
    text: detail.modelRoot.scanning ? "" : detail.strings.t("detail.selectPrompt")
    color: detail.foreground
    opacity: 0.45
    width: Math.min(parent.width - Style.space(40), Style.space(300))
    horizontalAlignment: Text.AlignHCenter
    wrapMode: Text.WordWrap
    font.family: detail.fontFamily
    font.pixelSize: Style.font.caption
  }

  Flickable {
    id: flick
    anchors.fill: parent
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

      // Title block: name, kind/meta line, state pill, actions.
      Item {
        width: parent.width
        height: titleColumn.implicitHeight

        Column {
          id: titleColumn
          width: parent.width - actions.width - Style.space(8)
          spacing: Style.space(4)

          Text {
            width: parent.width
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
            spacing: Style.space(10)

            Rectangle {
              visible: detail.record && detail.record.kind !== "diagnostic" && detail.record.kind !== "marketplace"
              anchors.verticalCenter: parent.verticalCenter
              width: pillText.implicitWidth + Style.space(14)
              height: pillText.implicitHeight + Style.space(4)
              radius: height / 2
              color: Util.alpha(detail.stateColor(detail.record ? detail.record.state : ""), 0.16)
              border.color: detail.stateColor(detail.record ? detail.record.state : "")
              border.width: 1

              Text {
                id: pillText
                anchors.centerIn: parent
                textFormat: Text.PlainText
                text: detail.record ? detail.modelRoot.stateLabel(detail.record.state) : ""
                color: detail.stateColor(detail.record ? detail.record.state : "")
                font.family: detail.fontFamily
                font.pixelSize: Style.font.caption
                font.bold: true
              }
            }

            Text {
              anchors.verticalCenter: parent.verticalCenter
              textFormat: Text.PlainText
              text: detail.metaLine(detail.record)
              color: detail.foreground
              opacity: 0.55
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
            }

            // Still active for other agents, but off for these: "Off in Codex".
            Text {
              readonly property var off: detail.record && detail.record.state !== "disabled"
                ? (detail.record.offClients || []) : []
              visible: off.length > 0
              anchors.verticalCenter: parent.verticalCenter
              textFormat: Text.PlainText
              text: visible ? detail.strings.t("detail.offIn").arg(off.map(function(client) {
                return detail.modelRoot.clientLabel(client)
              }).join(", ")) : ""
              color: detail.warnColor
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
            }
          }
        }

        Row {
          id: actions
          anchors.right: parent.right
          anchors.top: parent.top
          spacing: Style.space(4)
          visible: detail.record && detail.record.path !== ""

          PanelActionButton {
            iconText: "⧉"
            tooltipText: detail.strings.t("detail.copyPath") + " (y)"
            foreground: detail.foreground
            hoverColor: Commons.Color.accent
            fontFamily: detail.fontFamily
            size: Style.space(26)
            focusable: true
            Accessible.name: detail.strings.t("detail.copyPath")
            onClicked: detail.modelRoot.copySelectedPath()
          }

          PanelActionButton {
            iconText: ">_"
            tooltipText: detail.strings.t("detail.openTui") + " (t)"
            foreground: detail.foreground
            hoverColor: Commons.Color.accent
            fontFamily: detail.fontFamily
            size: Style.space(26)
            focusable: true
            enabled: !detail.modelRoot.pathActionRunning
            Accessible.name: detail.strings.t("detail.openTui")
            onClicked: detail.modelRoot.openInTerminal()
          }

          PanelActionButton {
            iconText: detail.modelRoot.pathActionRunning ? detail.modelRoot.actionSpinner : "↗"
            tooltipText: detail.modelRoot.pathActionRunning ? detail.strings.t("detail.openingFolder")
              : detail.strings.t("detail.openFolder") + " (↵ / e)"
            foreground: detail.foreground
            hoverColor: Commons.Color.accent
            fontFamily: detail.fontFamily
            size: Style.space(26)
            focusable: true
            enabled: !detail.modelRoot.pathActionRunning
            Accessible.name: detail.strings.t("detail.openFolder")
            onClicked: detail.modelRoot.openSelectedPath()
          }
        }
      }

      // Description.
      Text {
        width: parent.width
        visible: text !== ""
        textFormat: Text.PlainText
        text: detail.record ? String(detail.record.kind === "mcp" ? "" : detail.record.summary || "")
          .replace(/\s+/g, " ").trim() : ""
        color: detail.foreground
        opacity: 0.85
        font.family: detail.fontFamily
        font.pixelSize: Style.font.bodySmall
        // The inspector scrolls; never cut the description mid-word.
        wrapMode: Text.WordWrap
        lineHeight: 1.15
      }

      // Ownership and control: the core question of this panel.
      Column {
        width: parent.width
        spacing: Style.space(6)
        visible: detail.record && ["skill", "mcp", "plugin"].indexOf(detail.record.kind) >= 0

        SectionLabel { text: detail.strings.t("detail.section.ownership") }

        Field {
          label: detail.strings.t("detail.installedBy")
          value: detail.record ? detail.modelRoot.ownerSentence(detail.record) : ""
        }
        Field {
          label: detail.strings.t("detail.canDisable")
          value: detail.record ? detail.modelRoot.disableSentence(detail.record) : ""
        }
        Field {
          label: detail.strings.t("detail.canRemove")
          value: detail.record ? detail.modelRoot.removeSentence(detail.record) : ""
        }

        // The exact instruction, in a quiet card with a copy action.
        Rectangle {
          width: parent.width
          // Hidden when buttons do it, or the steps card below says it.
          visible: detail.record && detail.record.how !== ""
            && !(detail.pluginSteps && detail.pluginSteps.hideHow)
            && !(detail.record.kind === "plugin" && detail.modelRoot.manageActions(detail.record).length > 0)
          height: visible ? howLabel.implicitHeight + howText.implicitHeight + Style.space(20) : 0
          radius: Style.cornerRadius
          color: Qt.rgba(detail.foreground.r, detail.foreground.g, detail.foreground.b, 0.05)
          border.color: Qt.rgba(detail.foreground.r, detail.foreground.g, detail.foreground.b, 0.10)
          border.width: 1

          Text {
            id: howLabel
            x: Style.space(10)
            y: Style.space(8)
            width: howText.width
            textFormat: Text.PlainText
            text: detail.strings.t("detail.toDisable") + (detail.record && detail.record.configPath !== ""
              ? "  ·  " + detail.modelRoot.shortPath(detail.record.configPath) : "")
            color: detail.foreground
            opacity: 0.5
            font.family: detail.fontFamily
            font.pixelSize: Style.font.caption
            font.letterSpacing: 0.4
            elide: Text.ElideMiddle
          }

          Text {
            id: howText
            x: Style.space(10)
            y: howLabel.y + howLabel.implicitHeight + Style.space(4)
            width: parent.width - x - copyHow.width - Style.space(16)
            textFormat: Text.PlainText
            text: detail.record ? detail.record.how : ""
            color: detail.foreground
            opacity: 0.85
            font.family: detail.fontFamily
            font.pixelSize: Style.font.caption
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
          }

          PanelActionButton {
            id: copyHow
            anchors.right: parent.right
            anchors.rightMargin: Style.space(4)
            anchors.top: parent.top
            anchors.topMargin: Style.space(4)
            iconText: "⧉"
            tooltipText: detail.strings.t("detail.copyInstruction")
            foreground: detail.foreground
            hoverColor: Commons.Color.accent
            fontFamily: detail.fontFamily
            size: Style.space(22)
            onClicked: detail.modelRoot.copyText(detail.record.how, detail.strings.t("action.copiedInstruction"))
          }
        }

        // The disable card already names the file when it shows.
        Field {
          label: detail.strings.t("detail.controlledIn")
          value: detail.record && detail.record.how === "" ? detail.modelRoot.shortPath(detail.record.configPath) : ""
          wrap: false
        }

        // A plugin's skill or MCP server links back to the plugin that
        // turns it on and off.
        Item {
          id: partOf
          readonly property var plugin: detail.modelRoot.pluginOf(detail.record)
          width: parent.width
          visible: !!plugin
          height: visible ? partOfChip.implicitHeight : 0

          Text {
            width: detail.labelWidth
            anchors.verticalCenter: partOfChip.verticalCenter
            textFormat: Text.PlainText
            text: detail.strings.t("detail.partOf")
            color: detail.foreground
            opacity: 0.5
            font.family: detail.fontFamily
            font.pixelSize: Style.font.caption
          }
          LinkChip {
            id: partOfChip
            x: detail.labelWidth + Style.space(10)
            target: partOf.plugin
            prefix: "\u{F0431} "
          }
        }

        // What can be done to it. Every button opens a terminal running
        // `loadglass manage …`, which prints the exact plan and
        // asks before running; the panel rescans when it closes.
        Item {
          id: manageBlock
          readonly property var actions: {
            detail.modelRoot.recordsRevision
            return detail.modelRoot.manageActions(detail.record)
          }
          readonly property var targets: {
            detail.modelRoot.recordsRevision
            return detail.modelRoot.linkTargets(detail.record)
          }
          width: parent.width
          // Computed directly rather than from `actions`/`targets`: those are
          // initialised after this binding first runs and would not notify it.
          readonly property bool hasAny: {
            detail.modelRoot.recordsRevision
            return detail.modelRoot.manageActions(detail.record).length > 0
              || detail.modelRoot.linkTargets(detail.record).length > 0
          }
          visible: hasAny
          height: hasAny ? manageColumn.implicitHeight + Style.space(4) : 0

          Text {
            width: detail.labelWidth
            y: Style.space(8)
            textFormat: Text.PlainText
            text: detail.strings.t("manage.title")
            color: detail.foreground
            opacity: 0.5
            font.family: detail.fontFamily
            font.pixelSize: Style.font.caption
          }

          Column {
            id: manageColumn
            x: detail.labelWidth + Style.space(10)
            y: Style.space(2)
            width: parent.width - x
            spacing: Style.space(6)

            // Link the skill folder into clients that do not read it yet.
            Flow {
              width: parent.width
              spacing: Style.space(6)
              visible: manageBlock.targets.length > 0 && !detail.modelRoot.manageRunning

              Text {
                height: Style.space(26)
                verticalAlignment: Text.AlignVCenter
                textFormat: Text.PlainText
                text: detail.strings.t("detail.addTo")
                color: detail.foreground
                opacity: 0.6
                font.family: detail.fontFamily
                font.pixelSize: Style.font.caption
              }

              Repeater {
                model: manageBlock.targets
                delegate: Item {
                  id: targetChip
                  required property var modelData
                  readonly property string clientId: String(modelData)
                  implicitWidth: targetRow.implicitWidth + Style.space(14)
                  implicitHeight: Style.space(26)

                  Rectangle {
                    anchors.fill: parent
                    radius: Style.cornerRadius
                    color: "transparent"
                    border.width: 1
                    border.color: Qt.rgba(detail.foreground.r, detail.foreground.g, detail.foreground.b,
                      targetMouse.containsMouse ? 0.6 : 0.22)
                    Behavior on border.color { ColorAnimation { duration: Style.duration(120) } }
                  }

                  Row {
                    id: targetRow
                    anchors.centerIn: parent
                    spacing: Style.space(5)

                    Text {
                      anchors.verticalCenter: parent.verticalCenter
                      textFormat: Text.PlainText
                      text: "+"
                      color: Commons.Color.accent
                      font.family: detail.fontFamily
                      font.pixelSize: Style.font.caption
                      font.bold: true
                    }

                    ClientLogoStack {
                      anchors.verticalCenter: parent.verticalCenter
                      strings: detail.strings
                      identities: [targetChip.clientId]
                      iconForClient: detail.iconForClient
                      foreground: detail.foreground
                      fontFamily: detail.fontFamily
                      markSize: Style.space(15)
                    }

                    Text {
                      anchors.verticalCenter: parent.verticalCenter
                      textFormat: Text.PlainText
                      text: detail.modelRoot.clientLabel(targetChip.clientId)
                      color: detail.foreground
                      font.family: detail.fontFamily
                      font.pixelSize: Style.font.caption
                    }
                  }

                  MouseArea {
                    id: targetMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: detail.modelRoot.linkSkill(detail.record, targetChip.clientId)
                  }

                  PanelToolTip {
                    visible: targetMouse.containsMouse
                    text: detail.strings.t("manage.linkTooltip").arg(detail.modelRoot.skillDirOf(targetChip.clientId))
                  }
                }
              }
            }

            Flow {
              width: parent.width
              spacing: Style.space(8)
              visible: manageBlock.actions.length > 0 || detail.modelRoot.manageRunning

              Text {
                visible: detail.modelRoot.manageRunning
                height: Style.space(28)
                verticalAlignment: Text.AlignVCenter
                textFormat: Text.PlainText
                // Names the action that is waiting, e.g. "Remove figma ·
                // waiting for the terminal…".
                text: detail.modelRoot.actionSpinner + "  " + (detail.modelRoot.actionStatus !== ""
                  ? detail.modelRoot.actionStatus : detail.strings.t("manage.waiting"))
                color: Commons.Color.accent
                font.family: detail.fontFamily
                font.pixelSize: Style.font.caption
              }

              Repeater {
                model: detail.modelRoot.manageRunning ? [] : manageBlock.actions
                delegate: Button {
                  required property var modelData
                  text: modelData.label
                  tooltipText: detail.strings.t("manage.asksFirst").arg(modelData.tooltip)
                  bordered: true
                  // Destructive ones are red and come last; every one shows
                  // the exact command and asks before it runs.
                  foreground: modelData.danger ? Commons.Color.urgent : detail.foreground
                  accent: modelData.danger ? Commons.Color.urgent : Commons.Color.accent
                  // A red tint so Remove reads as destructive at a glance.
                  background: modelData.danger
                    ? Qt.rgba(Commons.Color.urgent.r, Commons.Color.urgent.g, Commons.Color.urgent.b, 0.16)
                    : "transparent"
                  fontFamily: detail.fontFamily
                  fontSize: Style.font.caption
                  Accessible.name: modelData.label
                  onClicked: detail.modelRoot.runManage(modelData.args, modelData.runLabel)
                }
              }
            }
          }
        }

        // An agent with no command for this (Cursor): the exact steps to do
        // it there. Never a fake button.
        Rectangle {
          id: stepsCard
          readonly property var info: detail.pluginSteps
          width: parent.width
          visible: !!info
          height: visible ? stepsColumn.implicitHeight + Style.space(20) : 0
          radius: Style.cornerRadius
          color: Qt.rgba(detail.foreground.r, detail.foreground.g, detail.foreground.b, 0.05)
          border.color: Qt.rgba(detail.foreground.r, detail.foreground.g, detail.foreground.b, 0.10)
          border.width: 1

          Column {
            id: stepsColumn
            x: Style.space(10)
            y: Style.space(8)
            width: parent.width - Style.space(20)
            spacing: Style.space(6)

            Text {
              width: parent.width
              textFormat: Text.PlainText
              text: stepsCard.info ? stepsCard.info.title : ""
              color: detail.foreground
              opacity: 0.5
              // Same label style as the "To disable" card above.
              font.capitalization: Font.AllUppercase
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
              font.letterSpacing: 0.4
              elide: Text.ElideRight
            }

            Text {
              width: parent.width
              textFormat: Text.PlainText
              text: stepsCard.info ? stepsCard.info.reason : ""
              color: detail.foreground
              opacity: 0.85
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
              wrapMode: Text.WordWrap
            }

            Repeater {
              model: stepsCard.info ? stepsCard.info.steps : []
              delegate: Item {
                required property var modelData
                required property int index
                width: stepsColumn.width
                height: stepText.implicitHeight

                Text {
                  id: stepNumber
                  width: Style.space(16)
                  textFormat: Text.PlainText
                  text: Commons.I18n.formatNumber(index + 1)
                  color: Commons.Color.accent
                  font.family: detail.fontFamily
                  font.pixelSize: Style.font.caption
                  font.bold: true
                }
                Text {
                  id: stepText
                  x: stepNumber.width + Style.space(4)
                  width: parent.width - x
                  textFormat: Text.PlainText
                  text: modelData
                  color: detail.foreground
                  opacity: 0.85
                  font.family: detail.fontFamily
                  font.pixelSize: Style.font.caption
                  wrapMode: Text.WordWrap
                }
              }
            }

            Text {
              width: parent.width
              visible: text !== ""
              textFormat: Text.PlainText
              text: stepsCard.info ? stepsCard.info.note : ""
              color: detail.warnColor
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
              wrapMode: Text.WordWrap
            }
          }
        }
      }

      // MCP connection evidence.
      Column {
        width: parent.width
        spacing: Style.space(6)
        visible: detail.record && detail.record.kind === "mcp"

        SectionLabel { text: detail.strings.t("detail.section.connection") }
        Field { label: detail.strings.t("detail.transport"); value: detail.record ? detail.record.transport : "" }
        Field { label: detail.strings.t("detail.endpoint"); value: detail.record ? detail.modelRoot.shortPath(String(detail.record.endpoint || "")) : "" }
        Field {
          label: detail.strings.t("detail.envKeys")
          value: detail.record && detail.record.environmentKeys ? detail.record.environmentKeys.join(", ") : ""
        }
        Field {
          label: detail.strings.t("detail.warning")
          value: detail.record && detail.record.hasSecretRisk ? detail.strings.t("detail.secretWarning") : ""
          valueColor: detail.warnColor
        }
      }

      // Diagnostics.
      Column {
        width: parent.width
        spacing: Style.space(6)
        visible: detail.record && detail.record.kind === "diagnostic"

        SectionLabel { text: detail.strings.t("detail.section.issue") }
        Field { label: detail.strings.t("detail.severity"); value: detail.record ? detail.record.status : "" }
        Field { label: detail.strings.t("detail.fix"); value: detail.record ? detail.record.recovery : "" }
      }

      // Who can load it.
      Column {
        width: parent.width
        spacing: Style.space(6)
        visible: detail.record && detail.record.kind !== "diagnostic"

        SectionLabel { text: detail.strings.t("detail.section.clients") }
        Field {
          label: detail.strings.t("detail.forClient").arg(detail.modelRoot.facetLabel("client"))
          // The reason is the CLI's own sentence.
          value: detail.modelRoot.effectiveActive && detail.record
            ? detail.modelRoot.effectiveOf(detail.record).reason.replace(/^effective/, detail.strings.t("detail.loaded"))
              || detail.strings.t("detail.notRead") : ""
          valueColor: detail.record && detail.modelRoot.effectiveOf(detail.record).status === "effective"
            ? Commons.Color.accent : detail.foreground
        }
        // One answer everywhere: the same readers the list row shows, as
        // logo chips; clients it was placed for but you do not have, dimmed.
        Item {
          id: readersRow
          readonly property var readers: {
            detail.modelRoot.recordsRevision
            return detail.modelRoot.readersOf(detail.record)
          }
          width: parent.width
          visible: readers.installed.length + readers.absent.length > 0
          height: visible ? readersFlow.implicitHeight : 0

          Text {
            width: detail.labelWidth
            y: Style.space(4)
            textFormat: Text.PlainText
            text: detail.strings.t("detail.readBy")
            color: detail.foreground
            opacity: 0.5
            font.family: detail.fontFamily
            font.pixelSize: Style.font.caption
          }

          Flow {
            id: readersFlow
            x: detail.labelWidth + Style.space(10)
            width: parent.width - x
            spacing: Style.space(6)

            Repeater {
              model: readersRow.readers.installed.concat(readersRow.readers.absent)
              // A reader whose agent documents a per-item switch (the
              // snapshot's control.toggleFor) gets a state dot and toggles
              // on click through the manage terminal; every other reader
              // looks exactly as before. The dot keeps a fixed slot, so
              // turning it off or on never moves the row.
              delegate: Item {
                id: readerChip
                required property var modelData
                required property int index
                readonly property bool absent: index >= readersRow.readers.installed.length
                readonly property string clientId: String(modelData)
                readonly property var toggle: {
                  detail.modelRoot.recordsRevision
                  return absent ? null : detail.modelRoot.readerSwitch(detail.record, clientId)
                }
                readonly property bool hasToggle: toggle !== null
                // Off for this agent: its switch says so, or the scan's
                // disabledFor does (another agent may still load it).
                readonly property bool isOff: (hasToggle && toggle.off === true)
                  || (!absent && (detail.record.offClients || []).indexOf(clientId) >= 0)
                readonly property bool busy: hasToggle && detail.modelRoot.manageRunning
                  && detail.modelRoot.switchRunning === detail.modelRoot.switchKey(detail.record, clientId)
                readonly property bool clickable: hasToggle && toggle.switchable === true
                  && !detail.modelRoot.manageRunning
                readonly property int pad: hasToggle ? Style.space(5) : 0
                readonly property string label: detail.modelRoot.clientLabel(modelData)
                readonly property string offText: isOff ? detail.modelRoot.offIn(clientId) : ""
                readonly property string hint: !hasToggle ? offText
                  : busy ? detail.strings.t("manage.waiting")
                  : toggle.viaPlugin ? detail.strings.t("detail.switchPluginOff")
                  : (isOff ? offText + " · " : "") + detail.strings.t("manage.asksFirst").arg(
                      detail.strings.t(isOff ? "detail.switchOn" : "detail.switchOff").arg(label))
                implicitWidth: chipRow.implicitWidth + pad * 2
                implicitHeight: Style.space(22)
                width: implicitWidth
                height: implicitHeight
                opacity: absent ? 0.45 : 1
                Accessible.role: clickable ? Accessible.Button : Accessible.StaticText
                Accessible.name: hint !== "" ? label + " · " + hint : label

                Rectangle {
                  anchors.fill: parent
                  visible: readerChip.hasToggle
                  radius: Style.cornerRadius
                  color: Qt.rgba(detail.foreground.r, detail.foreground.g, detail.foreground.b,
                    chipMouse.containsMouse && readerChip.clickable ? 0.08 : 0)
                  Behavior on color { ColorAnimation { duration: Style.duration(120) } }
                }

                Row {
                  id: chipRow
                  x: readerChip.pad
                  height: parent.height
                  spacing: Style.space(5)

                  // State slot: filled = on, hollow = off, spinner while
                  // its terminal is open.
                  Text {
                    visible: readerChip.hasToggle
                    width: Style.space(10)
                    anchors.verticalCenter: parent.verticalCenter
                    horizontalAlignment: Text.AlignHCenter
                    textFormat: Text.PlainText
                    text: readerChip.busy ? detail.modelRoot.actionSpinner : readerChip.isOff ? "○" : "●"
                    color: readerChip.busy || !readerChip.isOff ? Commons.Color.accent : detail.foreground
                    opacity: readerChip.isOff && !readerChip.busy ? 0.6 : 1
                    font.family: detail.fontFamily
                    font.pixelSize: readerChip.busy ? Style.font.caption : Math.round(Style.font.caption * 0.75)
                  }
                  ClientLogoStack {
                    anchors.verticalCenter: parent.verticalCenter
                    opacity: readerChip.isOff ? 0.45 : 1
                    strings: detail.strings
                    identities: [readerChip.clientId]
                    iconForClient: detail.iconForClient
                    foreground: detail.foreground
                    fontFamily: detail.fontFamily
                    markSize: Style.space(15)
                  }
                  Text {
                    anchors.verticalCenter: parent.verticalCenter
                    textFormat: Text.PlainText
                    text: readerChip.absent ? detail.strings.t("detail.clientNotInstalled").arg(readerChip.label)
                      : readerChip.label
                    color: detail.foreground
                    opacity: readerChip.isOff ? 0.55 : 1
                    font.family: detail.fontFamily
                    font.pixelSize: Style.font.caption
                    font.strikeout: readerChip.isOff
                  }
                }

                MouseArea {
                  id: chipMouse
                  anchors.fill: parent
                  enabled: readerChip.hasToggle || readerChip.isOff
                  hoverEnabled: true
                  cursorShape: readerChip.clickable ? Qt.PointingHandCursor : Qt.ArrowCursor
                  onClicked: if (readerChip.clickable) detail.modelRoot.toggleReader(detail.record, readerChip.clientId)
                }

                PanelToolTip {
                  visible: readerChip.hint !== "" && chipMouse.containsMouse
                  text: readerChip.hint
                }
              }
            }
          }
        }
        Field {
          label: detail.strings.t("detail.via")
          value: detail.record && detail.record.client === "shared" ? detail.strings.t("detail.sharedFolder") : ""
        }
        Field {
          // Estimate: name + description stay in context; the body loads on use.
          label: detail.strings.t("detail.context")
          value: detail.record && detail.record.kind === "skill" && detail.record.alwaysOnTokens >= 0
            ? detail.strings.t("detail.contextValue").arg(detail.modelRoot.tokenCount(detail.record.alwaysOnTokens))
              .arg(detail.modelRoot.tokenCount(detail.record.fullTokens))
            : ""
        }
        Field {
          label: detail.strings.t("detail.source")
          value: detail.record ? detail.record.lockSource : ""
        }
        Field {
          label: detail.strings.t("detail.copies")
          value: detail.record && detail.record.copyCount > 1
            ? detail.strings.tn(detail.record.drift === "version" ? "detail.copiesVersion"
                : detail.record.drift === "content" ? "detail.copiesContent" : "detail.copiesIdentical",
                detail.record.copyCount).arg(Commons.I18n.formatNumber(detail.record.copyCount))
            : ""
          valueColor: detail.record && detail.record.drift !== "none" ? detail.warnColor : detail.foreground
        }
        Field {
          label: detail.strings.t("detail.marketplace")
          value: detail.record ? detail.record.marketplaceName : ""
        }
      }

      // What a plugin brings. Turning the plugin off turns all of it off.
      Column {
        id: contents
        readonly property var childRecords: detail.modelRoot.pluginChildren(detail.record)
        readonly property var parts: detail.modelRoot.pluginParts(detail.record)
        width: parent.width
        spacing: Style.space(6)
        visible: !!detail.record && detail.record.kind === "plugin"

        SectionLabel { text: detail.strings.t("detail.section.contents") }
        Text {
          width: parent.width
          textFormat: Text.PlainText
          text: contents.parts.length > 0
            ? (contents.childRecords.length > 0
              ? detail.strings.t("detail.contentsAllOff").arg(contents.parts.join(" · "))
              : contents.parts.join(" · "))
            : detail.strings.t("detail.contentsEmpty")
          color: detail.foreground
          opacity: 0.85
          font.family: detail.fontFamily
          font.pixelSize: Style.font.caption
          wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }
        Flow {
          width: parent.width
          spacing: Style.space(6)
          visible: contents.childRecords.length > 0
          Repeater {
            model: contents.childRecords
            delegate: LinkChip {
              required property var modelData
              target: modelData
              // Nerd Font marks: skill (open book), MCP server (plug).
              prefix: modelData.kind === "mcp" ? "\u{F06A5} " : "\u{F05DA} "
            }
          }
        }
      }

      // Every path that reaches this record.
      Column {
        width: parent.width
        spacing: Style.space(6)
        visible: detail.record && detail.record.path !== ""

        // Links to one file read as: the source, then every link to it.
        readonly property bool linked: !!detail.record && detail.record.locations.length > 1
          && detail.record.duplicateKind !== "copy"
        readonly property var ordered: {
          if (!detail.record) return []
          var list = detail.record.locations.length > 0 ? detail.record.locations.slice()
            : [{ path: detail.record.path, isSymlink: detail.record.isSymlink }]
          list.sort(function(left, right) { return (left.isSymlink ? 1 : 0) - (right.isSymlink ? 1 : 0) })
          return list
        }

        SectionLabel {
          text: detail.record && detail.record.locations.length > 1
            ? (detail.record.duplicateKind === "copy"
              ? detail.strings.tn("detail.section.copies", detail.record.locations.length)
                .arg(Commons.I18n.formatNumber(detail.record.locations.length))
              : detail.strings.tn("detail.section.linked", detail.record.locations.length - 1)
                .arg(Commons.I18n.formatNumber(detail.record.locations.length - 1)))
            : detail.strings.t("detail.section.location")
        }

        Repeater {
          id: locationRepeater
          readonly property bool linked: parent.linked
          // Separate copies of one skill: a copy the CLI can keep (the
          // snapshot's group.canKeep) can become the one the others link to
          // (manage dedupe; the terminal shows the plan and asks).
          readonly property bool canDedupe: !!detail.record && detail.record.kind === "skill"
            && detail.record.copyCount > 1 && detail.record.owner !== "inactive"
            && detail.modelRoot.manageName(detail.record) !== ""
          function canKeep(location) {
            return canDedupe && !!location && location.canKeep === true
              && location.isSymlink !== true && String(location.path || "").indexOf("/") === 0
          }
          model: parent.ordered
          delegate: Item {
            required property var modelData
            width: parent.width
            height: pathText.implicitHeight + Style.space(4)

            Text {
              id: pathText
              x: modelData.isSymlink === true && locationRepeater.linked ? Style.space(14) : 0
              width: parent.width - x - linkTag.width - Style.space(6)
                - (keepAction.visible ? keepAction.implicitWidth + Style.space(8) : 0)
              textFormat: Text.PlainText
              text: (modelData.isSymlink === true && locationRepeater.linked ? "↳ " : "")
                + detail.modelRoot.shortPath(modelData.path)
              color: detail.foreground
              opacity: 0.8
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
              wrapMode: Text.WrapAnywhere
            }

            Text {
              id: linkTag
              // Next to its path, not across the panel.
              x: Math.min(parent.width - implicitWidth, pathText.x + pathText.contentWidth + Style.space(8))
              visible: modelData.isSymlink === true
              textFormat: Text.PlainText
              text: visible ? detail.strings.t("detail.link") : ""
              color: detail.foreground
              opacity: 0.45
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
            }

            Text {
              id: keepAction
              x: Math.min(parent.width - implicitWidth,
                pathText.x + pathText.contentWidth + Style.space(8)
                + (linkTag.visible ? linkTag.implicitWidth + Style.space(8) : 0))
              visible: locationRepeater.canKeep(modelData) && !detail.modelRoot.manageRunning
              textFormat: Text.PlainText
              text: visible ? detail.strings.t("detail.keepThisCopy") : ""
              color: Commons.Color.accent
              opacity: keepMouse.containsMouse ? 1 : 0.8
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
              font.underline: keepMouse.containsMouse
              Accessible.role: Accessible.Button
              Accessible.name: text

              MouseArea {
                id: keepMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: detail.modelRoot.dedupeKeep(detail.record, modelData)
              }

              PanelToolTip {
                visible: keepMouse.containsMouse
                text: detail.strings.t("detail.keepThisCopyTooltip").arg(detail.modelRoot.manageName(detail.record))
              }
            }
          }
        }

        Field {
          label: detail.strings.t("detail.pointsTo")
          visible: value !== ""
          value: detail.record && detail.record.canonicalPath !== ""
            && detail.record.canonicalPath !== detail.record.path
            && detail.record.locations.length <= 1
            ? detail.modelRoot.shortPath(detail.record.canonicalPath) : ""
        }
      }
    }
  }
}
