import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// First-run welcome, shown once over the inventory.
//   1. Your setup: the first scan with its step and progress, then the
//      agents found (logos) and the skill / MCP / plugin / issue counts and
//      the always-loaded context estimate, all from the snapshot. A failed,
//      partial or empty scan says what to do next (CLI not found → install
//      it or set its path).
//   2. What you can do: three things, one line each, then Start.
// Esc skips from any step; Enter or → goes on, ← goes back, r rescans.
// Finishing or skipping saves `welcomeSeen`; Settings → Welcome and the
// `welcome` IPC method open it again. Motion is the shell's: fades and a
// small scale under 200 ms with Style.duration (0 when animations are off),
// plus the scan spinner that every loading state shows.
Item {
  id: sheet

  required property var modelRoot
  required property color foreground
  required property color background
  required property string fontFamily
  property var iconForClient: null
  property Item keyCatcher: null

  readonly property var strings: modelRoot.strings
  readonly property bool open: modelRoot.welcomeOpen
  readonly property int stepCount: 2
  property int step: 0
  readonly property var stats: modelRoot.welcomeStats
  readonly property bool hasSnapshot: !!modelRoot.snapshot
  readonly property bool startFailed: String(modelRoot.scanner.errorKey || "") === "scan.errorStart"
  readonly property bool failed: !modelRoot.scanning && !hasSnapshot && modelRoot.lastError !== ""

  visible: open || fade.running
  opacity: open ? 1 : 0
  Behavior on opacity { NumberAnimation { id: fade; duration: Style.duration(open ? 180 : 120); easing.type: Easing.OutCubic } }

  onOpenChanged: if (open) {
    sheet.step = 0
    Qt.callLater(function() { keys.forceActiveFocus() })
  }

  function focusKeys() { keys.forceActiveFocus() }

  function close() {
    modelRoot.closeWelcome()
    if (sheet.keyCatcher) sheet.keyCatcher.forceActiveFocus()
  }
  function next() {
    if (sheet.step + 1 >= sheet.stepCount) sheet.close()
    else sheet.step++
  }
  function back() { if (sheet.step > 0) sheet.step-- }

  // Dims the inventory; a click outside the card does nothing, so a stray
  // click cannot dismiss the welcome before it was read.
  Rectangle {
    anchors.fill: parent
    color: sheet.background
    opacity: 0.82
    MouseArea { anchors.fill: parent }
  }

  FocusScope {
    id: keys
    anchors.fill: parent
    focus: sheet.open

    Keys.onPressed: function(event) {
      var text = String(event.text || "")
      if (event.key === Qt.Key_Escape) sheet.close()
      else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Right
               || (event.key === Qt.Key_Tab && !(event.modifiers & Qt.ShiftModifier)) || text === "l" || text === "n")
        sheet.next()
      else if (event.key === Qt.Key_Left || event.key === Qt.Key_Backtab || event.key === Qt.Key_Backspace
               || text === "h" || text === "b")
        sheet.back()
      else if (text === "r" || text === "R") sheet.modelRoot.refresh()
      else return
      event.accepted = true
    }
  }

  BorderSurface {
    id: card
    anchors.centerIn: parent
    width: Math.min(parent.width - Style.space(32), Style.space(620))
    height: Math.min(parent.height - Style.space(40),
      header.height + body.implicitHeight + footer.height + Style.space(72))
    radius: Style.cornerRadius
    color: Qt.rgba(sheet.background.r, sheet.background.g, sheet.background.b, 1)
    borderSpec: Border.flat(Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.25), 1)
    scale: sheet.open ? 1 : 0.97
    Behavior on scale { NumberAnimation { duration: Style.duration(180); easing.type: Easing.Bezier; easing.bezierCurve: Style.easeOut } }

    MouseArea { anchors.fill: parent; onClicked: keys.forceActiveFocus() }

    Item {
      id: header
      x: Style.space(20)
      y: Style.space(16)
      width: parent.width - Style.space(40)
      height: skipButton.implicitHeight

      Text {
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: "◒  " + sheet.strings.t("welcome.stepOf").arg(sheet.step + 1).arg(sheet.stepCount)
        color: sheet.foreground
        opacity: 0.6
        font.family: sheet.fontFamily
        font.pixelSize: Style.font.caption
      }

      Button {
        id: skipButton
        anchors.right: parent.right
        text: sheet.strings.t("welcome.skip") + "  esc"
        foreground: sheet.foreground
        fontFamily: sheet.fontFamily
        fontSize: Style.font.caption
        onClicked: sheet.close()
      }
    }

    Flickable {
      id: scroller
      anchors.top: header.bottom
      anchors.topMargin: Style.space(14)
      anchors.bottom: footer.top
      anchors.bottomMargin: Style.space(12)
      x: Style.space(20)
      width: parent.width - Style.space(40)
      clip: true
      contentHeight: body.implicitHeight
      boundsBehavior: Flickable.StopAtBounds
      interactive: contentHeight > height

      Column {
        id: body
        width: scroller.width
        spacing: Style.space(10)

        Text {
          width: body.width
          wrapMode: Text.WordWrap
          textFormat: Text.PlainText
          text: sheet.step === 0 ? sheet.strings.t("welcome.title") : sheet.strings.t("welcome.doTitle")
          color: sheet.foreground
          font.family: sheet.fontFamily
          font.pixelSize: Style.font.heading
          font.bold: true
          Accessible.role: Accessible.Heading
          Accessible.name: text
        }

        Text {
          width: body.width
          wrapMode: Text.WordWrap
          textFormat: Text.PlainText
          text: sheet.step === 0 ? sheet.strings.t("welcome.tagline") : sheet.strings.t("welcome.doLead")
          color: sheet.foreground
          opacity: 0.7
          font.family: sheet.fontFamily
          font.pixelSize: Style.font.bodySmall
        }

        Item { width: 1; height: Style.space(4) }

        // ------------------------------------------------ step 1: setup
        Column {
          visible: sheet.step === 0
          width: body.width
          spacing: Style.space(10)

          // The scan, with its step and a spinner.
          Column {
            visible: sheet.modelRoot.scanning
            width: parent.width
            spacing: Style.space(6)

            Row {
              width: parent.width
              spacing: Style.space(6)
              Text {
                textFormat: Text.PlainText
                text: sheet.modelRoot.spinner
                color: Commons.Color.accent
                font.family: sheet.fontFamily
                font.pixelSize: Style.font.caption
              }
              Text {
                width: parent.width - Style.space(20)
                textFormat: Text.PlainText
                text: sheet.modelRoot.progressMessage !== "" ? sheet.modelRoot.progressMessage
                  : sheet.strings.t("footer.scanning")
                color: sheet.foreground
                opacity: 0.7
                elide: Text.ElideRight
                font.family: sheet.fontFamily
                font.pixelSize: Style.font.caption
              }
            }
            // Progress from the CLI's "n/N" step count when it has one.
            Rectangle {
              width: parent.width
              height: Math.max(2, Style.space(3))
              radius: height / 2
              color: Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.12)
              Rectangle {
                readonly property var parts: String(sheet.modelRoot.scanner.progressCount || "").split("/")
                readonly property real fraction: parts.length === 2 && Number(parts[1]) > 0
                  ? Math.min(1, Number(parts[0]) / Number(parts[1])) : 0
                width: parent.width * fraction
                height: parent.height
                radius: parent.radius
                color: Commons.Color.accent
                Behavior on width { NumberAnimation { duration: Style.duration(160); easing.type: Easing.OutCubic } }
              }
            }
          }

          // The scan failed: the reason and what to do next.
          Column {
            visible: sheet.failed
            width: parent.width
            spacing: Style.space(8)

            Text {
              width: parent.width
              wrapMode: Text.WordWrap
              textFormat: Text.PlainText
              // "Could not start …" already says how to fix it.
              text: sheet.startFailed ? sheet.modelRoot.lastError
                : sheet.strings.t("welcome.failed").arg(sheet.modelRoot.lastError)
              color: Commons.Color.urgent
              font.family: sheet.fontFamily
              font.pixelSize: Style.font.caption
            }
            Text {
              visible: !sheet.startFailed
              width: parent.width
              wrapMode: Text.WordWrap
              textFormat: Text.PlainText
              text: sheet.modelRoot.cliMissing ? sheet.strings.t("welcome.cliMissing") : sheet.strings.t("welcome.failedNext")
              color: sheet.foreground
              opacity: 0.8
              font.family: sheet.fontFamily
              font.pixelSize: Style.font.caption
            }
            Row {
              spacing: Style.space(8)
              Button {
                text: sheet.strings.t("welcome.rescan") + "  r"
                bordered: true
                foreground: sheet.foreground
                fontFamily: sheet.fontFamily
                fontSize: Style.font.caption
                onClicked: sheet.modelRoot.refresh()
              }
              Button {
                visible: sheet.modelRoot.cliMissing
                text: sheet.strings.t("settings.title")
                bordered: true
                foreground: sheet.foreground
                fontFamily: sheet.fontFamily
                fontSize: Style.font.caption
                onClicked: { sheet.modelRoot.closeWelcome(); sheet.modelRoot.settingsSheetOpen = true }
              }
            }
          }

          Text {
            visible: !sheet.failed
            textFormat: Text.PlainText
            text: sheet.strings.t("welcome.found").toUpperCase()
            color: sheet.foreground
            opacity: 0.55
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            font.bold: true
          }

          Text {
            visible: !sheet.failed
            width: parent.width
            wrapMode: Text.WordWrap
            textFormat: Text.PlainText
            text: !sheet.hasSnapshot ? sheet.strings.t("welcome.agentsPending")
              : sheet.stats.agents.length === 0 ? sheet.strings.t("welcome.noAgents")
              : sheet.strings.tn("welcome.agents", sheet.stats.agents.length).arg(sheet.stats.agents.length)
            color: sheet.hasSnapshot && sheet.stats.agents.length === 0 ? Commons.Color.warning : sheet.foreground
            opacity: sheet.hasSnapshot ? 1 : 0.55
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.bodySmall
            font.bold: sheet.hasSnapshot && sheet.stats.agents.length > 0
          }

          // Agents found, each with its logo.
          Flow {
            visible: !sheet.failed && sheet.hasSnapshot && sheet.stats.agents.length > 0
            width: parent.width
            spacing: Style.space(6)
            Repeater {
              model: sheet.stats.agents
              delegate: Rectangle {
                id: agentChip
                required property string modelData
                implicitWidth: agentRow.implicitWidth + Style.space(16)
                implicitHeight: Style.space(26)
                radius: Style.cornerRadius
                color: "transparent"
                border.width: 1
                border.color: Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.18)
                opacity: 0
                Component.onCompleted: opacity = 1
                Behavior on opacity { NumberAnimation { duration: Style.duration(180); easing.type: Easing.OutCubic } }
                Row {
                  id: agentRow
                  anchors.centerIn: parent
                  spacing: Style.space(6)
                  Image {
                    anchors.verticalCenter: parent.verticalCenter
                    readonly property url icon: sheet.iconForClient ? sheet.iconForClient(agentChip.modelData) : ""
                    visible: String(icon) !== ""
                    source: icon
                    width: Style.space(14)
                    height: Style.space(14)
                    sourceSize.width: width * 2
                    sourceSize.height: height * 2
                    fillMode: Image.PreserveAspectFit
                    smooth: true
                  }
                  Text {
                    anchors.verticalCenter: parent.verticalCenter
                    textFormat: Text.PlainText
                    text: sheet.modelRoot.clientLabel(agentChip.modelData)
                    color: sheet.foreground
                    font.family: sheet.fontFamily
                    font.pixelSize: Style.font.caption
                  }
                }
              }
            }
          }

          // Counts: placeholders until the first snapshot is in.
          Row {
            visible: !sheet.failed
            width: parent.width
            spacing: Style.space(8)
            Repeater {
              model: [
                { kind: "skill", label: "kind.tab.skill", value: sheet.stats.skills },
                { kind: "mcp", label: "kind.tab.mcp", value: sheet.stats.mcps },
                { kind: "plugin", label: "kind.tab.plugin", value: sheet.stats.plugins },
                { kind: "diagnostic", label: "kind.tab.diagnostic", value: sheet.stats.issues }
              ]
              delegate: Rectangle {
                id: tile
                required property var modelData
                readonly property bool warn: modelData.kind === "diagnostic" && sheet.hasSnapshot && modelData.value > 0
                width: (parent.width - Style.space(8) * 3) / 4
                height: tileColumn.implicitHeight + Style.space(16)
                radius: Style.cornerRadius
                color: "transparent"
                border.width: 1
                border.color: tile.warn ? Commons.Color.warning
                  : Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.18)
                Column {
                  id: tileColumn
                  x: Style.space(10)
                  y: Style.space(8)
                  width: parent.width - Style.space(20)
                  Text {
                    textFormat: Text.PlainText
                    text: sheet.hasSnapshot ? String(tile.modelData.value) : "–"
                    color: tile.warn ? Commons.Color.warning : sheet.foreground
                    opacity: sheet.hasSnapshot ? 1 : 0.4
                    font.family: sheet.fontFamily
                    font.pixelSize: Style.font.heading
                    font.bold: true
                  }
                  Text {
                    width: parent.width
                    elide: Text.ElideRight
                    textFormat: Text.PlainText
                    text: sheet.strings.t(tile.modelData.label)
                    color: sheet.foreground
                    opacity: 0.65
                    font.family: sheet.fontFamily
                    font.pixelSize: Style.font.caption
                  }
                }
                Accessible.role: Accessible.StaticText
                Accessible.name: sheet.strings.t(tile.modelData.label) + ": "
                  + (sheet.hasSnapshot ? tile.modelData.value : "")
              }
            }
          }

          Text {
            visible: !sheet.failed && sheet.hasSnapshot && sheet.stats.tokens > 0
            width: parent.width
            textFormat: Text.PlainText
            text: sheet.strings.tn("footer.alwaysLoaded", sheet.stats.tokens).arg(sheet.modelRoot.tokenCount(sheet.stats.tokens))
            color: sheet.foreground
            opacity: 0.65
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
          }

          // The CLI is missing (even with an older inventory on screen), a
          // partial scan, or a later rescan that failed: say so.
          Text {
            readonly property bool partial: sheet.stats.partial
              || String(sheet.modelRoot.scanner.errorKey || "") === "scan.errorPartial"
            visible: !sheet.failed && (sheet.modelRoot.cliMissing
              || (sheet.hasSnapshot && (partial || sheet.modelRoot.lastError !== "")))
            width: parent.width
            wrapMode: Text.WordWrap
            textFormat: Text.PlainText
            text: sheet.modelRoot.cliMissing ? sheet.strings.t("welcome.cliMissing")
              : partial ? sheet.strings.t("welcome.partial") : sheet.modelRoot.lastError
            color: Commons.Color.warning
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
          }
        }

        // ---------------------------------------- step 2: what you can do
        Column {
          visible: sheet.step === 1
          width: body.width
          spacing: Style.space(8)

          Repeater {
            model: [
              { glyph: "◎", title: "welcome.do.inspect", hint: "welcome.do.inspectHint", keys: "c" },
              { glyph: "⏻", title: "welcome.do.disable", hint: "welcome.do.disableHint", keys: "↑↓" },
              { glyph: "⇄", title: "welcome.do.link", hint: "welcome.do.linkHint", keys: "" }
            ]
            delegate: Rectangle {
              id: ability
              required property var modelData
              width: parent.width
              height: abilityRow.implicitHeight + Style.space(18)
              radius: Style.cornerRadius
              color: "transparent"
              border.width: 1
              border.color: Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.15)
              Row {
                id: abilityRow
                x: Style.space(10)
                y: Style.space(9)
                width: parent.width - Style.space(20)
                spacing: Style.space(10)
                Text {
                  width: Style.space(22)
                  textFormat: Text.PlainText
                  text: ability.modelData.glyph
                  color: Commons.Color.accent
                  horizontalAlignment: Text.AlignHCenter
                  font.family: sheet.fontFamily
                  font.pixelSize: Style.font.body
                }
                Column {
                  width: parent.width - Style.space(32)
                  spacing: Style.space(3)
                  Row {
                    spacing: Style.space(8)
                    Text {
                      textFormat: Text.PlainText
                      text: sheet.strings.t(ability.modelData.title)
                      color: sheet.foreground
                      font.family: sheet.fontFamily
                      font.pixelSize: Style.font.bodySmall
                      font.bold: true
                    }
                    KeyCap {
                      visible: ability.modelData.keys !== ""
                      anchors.verticalCenter: parent.verticalCenter
                      keys: ability.modelData.keys
                      foreground: sheet.foreground
                      fontFamily: sheet.fontFamily
                    }
                  }
                  Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    textFormat: Text.PlainText
                    text: sheet.strings.t(ability.modelData.hint)
                    color: sheet.foreground
                    opacity: 0.65
                    font.family: sheet.fontFamily
                    font.pixelSize: Style.font.caption
                  }
                }
              }
            }
          }

          Text {
            width: parent.width
            wrapMode: Text.WordWrap
            textFormat: Text.PlainText
            text: sheet.strings.t("welcome.themeFollows")
            color: sheet.foreground
            opacity: 0.55
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
          }
        }
      }
    }

    Item {
      id: footer
      anchors.bottom: parent.bottom
      anchors.bottomMargin: Style.space(14)
      x: Style.space(20)
      width: parent.width - Style.space(40)
      height: nextButton.implicitHeight

      Row {
        anchors.verticalCenter: parent.verticalCenter
        spacing: Style.space(6)
        Repeater {
          model: sheet.stepCount
          delegate: Rectangle {
            required property int index
            width: Style.space(7)
            height: width
            radius: width / 2
            color: index === sheet.step ? Commons.Color.accent
              : Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.25)
          }
        }
      }

      Row {
        anchors.right: parent.right
        spacing: Style.space(8)
        Button {
          visible: sheet.step > 0
          text: sheet.strings.t("welcome.back") + "  ←"
          bordered: true
          foreground: sheet.foreground
          fontFamily: sheet.fontFamily
          fontSize: Style.font.caption
          onClicked: sheet.back()
        }
        Button {
          id: nextButton
          text: (sheet.step + 1 >= sheet.stepCount ? sheet.strings.t("welcome.start") : sheet.strings.t("welcome.next")) + "  ↵"
          bordered: true
          foreground: Commons.Color.accent
          fontFamily: sheet.fontFamily
          fontSize: Style.font.bodySmall
          onClicked: sheet.next()
        }
      }
    }
  }
}
