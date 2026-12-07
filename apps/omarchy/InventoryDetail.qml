import QtQuick
import QtQuick.Controls
import qs.Commons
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
  readonly property color warnColor: Color.flatColor("yellow", "#d6b25e")

  function stateColor(state) {
    switch (String(state || "")) {
    case "disabled": return detail.warnColor
    case "inactive": return Qt.rgba(foreground.r, foreground.g, foreground.b, 0.5)
    default: return Color.accent
    }
  }

  function metaLine(record) {
    if (!record) return ""
    var parts = [modelRoot.kindLabel(record.kind)]
    if (record.version !== "") parts.push("v" + record.version)
    if (record.scope !== "" && record.scope !== "global")
      parts.push(record.workspace !== "" ? "workspace " + record.workspace : record.scope)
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
      width: Style.space(96)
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
    color: chipMouse.containsMouse ? Qt.alpha(Color.accent, 0.18) : Qt.alpha(detail.foreground, 0.06)
    border.width: 1
    border.color: chipMouse.containsMouse ? Color.accent : Qt.alpha(detail.foreground, 0.14)
    Accessible.role: Accessible.Link
    Accessible.name: chip.target ? "Show " + chip.target.name : ""

    Text {
      id: chipText
      anchors.centerIn: parent
      textFormat: Text.PlainText
      text: chip.target ? chip.prefix + chip.target.name : ""
      color: chipMouse.containsMouse ? Color.accent : detail.foreground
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
    text: detail.modelRoot.scanning ? "" : "Select a record to see who installed it and how to turn it off."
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
            tooltipText: "Copy path (y)"
            foreground: detail.foreground
            hoverColor: Color.accent
            fontFamily: detail.fontFamily
            size: Style.space(26)
            focusable: true
            Accessible.name: "Copy path"
            onClicked: detail.modelRoot.copySelectedPath()
          }

          PanelActionButton {
            iconText: ">_"
            tooltipText: "Open in terminal UI (t)"
            foreground: detail.foreground
            hoverColor: Color.accent
            fontFamily: detail.fontFamily
            size: Style.space(26)
            focusable: true
            enabled: !detail.modelRoot.pathActionRunning
            Accessible.name: "Open in terminal UI"
            onClicked: detail.modelRoot.openInTerminal()
          }

          PanelActionButton {
            iconText: detail.modelRoot.pathActionRunning ? detail.modelRoot.actionSpinner : "↗"
            tooltipText: detail.modelRoot.pathActionRunning ? "Opening folder" : "Open folder (e)"
            foreground: detail.foreground
            hoverColor: Color.accent
            fontFamily: detail.fontFamily
            size: Style.space(26)
            focusable: true
            enabled: !detail.modelRoot.pathActionRunning
            Accessible.name: "Open folder"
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
        wrapMode: Text.WordWrap
        maximumLineCount: 8
        elide: Text.ElideRight
        lineHeight: 1.15
      }

      // Ownership and control: the core question of this panel.
      Column {
        width: parent.width
        spacing: Style.space(6)
        visible: detail.record && ["skill", "mcp", "plugin"].indexOf(detail.record.kind) >= 0

        SectionLabel { text: "OWNERSHIP" }

        Field {
          label: "Installed by"
          value: detail.record ? detail.modelRoot.ownerSentence(detail.record) : ""
        }
        Field {
          label: "Can disable"
          value: detail.record ? detail.modelRoot.disableSentence(detail.record) : ""
        }
        Field {
          label: "Can remove"
          value: detail.record ? detail.modelRoot.removeSentence(detail.record) : ""
        }

        // The exact instruction, in a quiet card with a copy action.
        Rectangle {
          width: parent.width
          visible: detail.record && detail.record.how !== ""
          height: visible ? howText.implicitHeight + Style.space(16) : 0
          radius: Style.cornerRadius
          color: Qt.rgba(detail.foreground.r, detail.foreground.g, detail.foreground.b, 0.05)
          border.color: Qt.rgba(detail.foreground.r, detail.foreground.g, detail.foreground.b, 0.10)
          border.width: 1

          Text {
            id: howText
            x: Style.space(10)
            y: Style.space(8)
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
            tooltipText: "Copy instruction"
            foreground: detail.foreground
            hoverColor: Color.accent
            fontFamily: detail.fontFamily
            size: Style.space(22)
            onClicked: detail.modelRoot.copyText(detail.record.how, "instruction")
          }
        }

        Field {
          label: "Controlled in"
          value: detail.record ? detail.modelRoot.shortPath(detail.record.configPath) : ""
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
            width: Style.space(96)
            anchors.verticalCenter: partOfChip.verticalCenter
            textFormat: Text.PlainText
            text: "Part of"
            color: detail.foreground
            opacity: 0.5
            font.family: detail.fontFamily
            font.pixelSize: Style.font.caption
          }
          LinkChip {
            id: partOfChip
            x: Style.space(106)
            target: partOf.plugin
            prefix: "\u{F0431} "
          }
        }

        // What can be done to it. Every button opens a terminal running
        // `skills-mcp-visualizer manage …`, which prints the exact plan and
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
            width: Style.space(96)
            y: Style.space(8)
            textFormat: Text.PlainText
            text: "Manage"
            color: detail.foreground
            opacity: 0.5
            font.family: detail.fontFamily
            font.pixelSize: Style.font.caption
          }

          Column {
            id: manageColumn
            x: Style.space(106)
            y: Style.space(2)
            width: parent.width - x
            spacing: Style.space(6)

            Flow {
              width: parent.width
              spacing: Style.space(8)
              visible: manageBlock.actions.length > 0 || detail.modelRoot.manageRunning

              Text {
                visible: detail.modelRoot.manageRunning
                height: Style.space(28)
                verticalAlignment: Text.AlignVCenter
                textFormat: Text.PlainText
                text: detail.modelRoot.actionSpinner + "  Waiting for the terminal…"
                color: Color.accent
                font.family: detail.fontFamily
                font.pixelSize: Style.font.caption
              }

              Repeater {
                model: detail.modelRoot.manageRunning ? [] : manageBlock.actions
                delegate: Button {
                  required property var modelData
                  text: modelData.label
                  tooltipText: modelData.tooltip + " · shows the command and asks first"
                  bordered: true
                  foreground: modelData.danger ? Color.urgent : detail.foreground
                  fontFamily: detail.fontFamily
                  fontSize: Style.font.caption
                  Accessible.name: modelData.label
                  onClicked: detail.modelRoot.runManage(modelData.args, modelData.label.replace(/…$/, "")
                    + " " + detail.record.name)
                }
              }
            }

            // Link the skill folder into clients that do not read it yet.
            Flow {
              width: parent.width
              spacing: Style.space(6)
              visible: manageBlock.targets.length > 0 && !detail.modelRoot.manageRunning

              Text {
                height: Style.space(26)
                verticalAlignment: Text.AlignVCenter
                textFormat: Text.PlainText
                text: "Add to"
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
                      color: Color.accent
                      font.family: detail.fontFamily
                      font.pixelSize: Style.font.caption
                      font.bold: true
                    }

                    ClientLogoStack {
                      anchors.verticalCenter: parent.verticalCenter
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
                    text: "Symlink this skill into " + detail.modelRoot.skillDirOf(targetChip.clientId)
                      + " (manage link). Nothing is copied or overwritten; Unlink undoes it."
                  }
                }
              }
            }
          }
        }
      }

      // MCP connection evidence.
      Column {
        width: parent.width
        spacing: Style.space(6)
        visible: detail.record && detail.record.kind === "mcp"

        SectionLabel { text: "CONNECTION" }
        Field { label: "Transport"; value: detail.record ? detail.record.transport : "" }
        Field { label: "Endpoint"; value: detail.record ? detail.record.endpoint : "" }
        Field {
          label: "Env keys"
          value: detail.record && detail.record.environmentKeys ? detail.record.environmentKeys.join(", ") : ""
        }
        Field {
          label: "Warning"
          value: detail.record && detail.record.hasSecretRisk
            ? "A literal secret is written in this config (value hidden). Move it to an environment variable." : ""
          valueColor: detail.warnColor
        }
      }

      // Diagnostics.
      Column {
        width: parent.width
        spacing: Style.space(6)
        visible: detail.record && detail.record.kind === "diagnostic"

        SectionLabel { text: "ISSUE" }
        Field { label: "Severity"; value: detail.record ? detail.record.status : "" }
        Field { label: "Fix"; value: detail.record ? detail.record.recovery : "" }
      }

      // Who can load it.
      Column {
        width: parent.width
        spacing: Style.space(6)
        visible: clientsValue.value !== ""

        SectionLabel { text: "CLIENTS" }
        Field {
          label: "For " + detail.modelRoot.facetLabel("client")
          value: detail.modelRoot.effectiveActive && detail.record
            ? detail.modelRoot.effectiveOf(detail.record).reason.replace(/^effective/, "Loaded")
              || "Not read by this client" : ""
          valueColor: detail.record && detail.modelRoot.effectiveOf(detail.record).status === "effective"
            ? Color.accent : detail.foreground
        }
        Field {
          id: clientsValue
          label: detail.record && (detail.record.client === "shared"
            || (detail.record.clients || []).length > 1) ? "Read by" : "Client"
          value: detail.record
            ? (detail.record.client === "shared"
              ? ((detail.record.readers || []).length > 0
                ? detail.record.readers.map(function(client) { return detail.modelRoot.clientLabel(client) }).join(", ")
                  + " (from the shared ~/.agents folder)"
                : "Every client that reads the shared ~/.agents folder")
              : detail.modelRoot.supportedClients(detail.record))
            : ""
        }
        Field {
          // Estimate: name + description stay in context; the body loads on use.
          label: "Context"
          value: detail.record && detail.record.kind === "skill" && detail.record.alwaysOnTokens >= 0
            ? "~" + detail.record.alwaysOnTokens + " tokens always loaded · ~"
              + detail.record.fullTokens + " when used"
            : ""
        }
        Field {
          label: "Source"
          value: detail.record ? detail.record.lockSource : ""
        }
        Field {
          label: "Copies"
          value: detail.record && detail.record.copyCount > 1
            ? detail.record.copyCount + " separate files share this name — "
              + (detail.record.drift === "version" ? "declared versions differ"
                : detail.record.drift === "content" ? "their contents differ" : "identical")
            : ""
          valueColor: detail.record && detail.record.drift !== "none" ? detail.warnColor : detail.foreground
        }
        Field {
          label: "Marketplace"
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

        SectionLabel { text: "CONTENTS" }
        Text {
          width: parent.width
          textFormat: Text.PlainText
          text: contents.parts.length > 0
            ? contents.parts.join(" · ") + (contents.childRecords.length > 0
              ? ". Disabling the plugin turns all of these off." : "")
            : "No skills, MCP servers, or other parts were found in this plugin."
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

        SectionLabel {
          text: detail.record && detail.record.locations.length > 1
            ? "LOCATIONS  ·  " + detail.record.locations.length
              + (detail.record.duplicateKind === "copy" ? " COPIES" : " LINKS TO ONE FILE")
            : "LOCATION"
        }

        Repeater {
          model: detail.record
            ? (detail.record.locations.length > 0 ? detail.record.locations : [{ path: detail.record.path, isSymlink: detail.record.isSymlink }])
            : []
          delegate: Item {
            required property var modelData
            width: parent.width
            height: pathText.implicitHeight + Style.space(4)

            Text {
              id: pathText
              width: parent.width - linkTag.width - Style.space(6)
              textFormat: Text.PlainText
              text: detail.modelRoot.shortPath(modelData.path)
              color: detail.foreground
              opacity: 0.8
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
              wrapMode: Text.WrapAnywhere
            }

            Text {
              id: linkTag
              anchors.right: parent.right
              visible: modelData.isSymlink === true
              textFormat: Text.PlainText
              text: visible ? "link" : ""
              color: detail.foreground
              opacity: 0.45
              font.family: detail.fontFamily
              font.pixelSize: Style.font.caption
            }
          }
        }

        Field {
          label: "Points to"
          visible: value !== ""
          value: detail.record && detail.record.canonicalPath !== ""
            && detail.record.canonicalPath !== detail.record.path
            && detail.record.duplicateKind !== "copy"
            ? detail.modelRoot.shortPath(detail.record.canonicalPath) : ""
        }
      }
    }
  }
}
