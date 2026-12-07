import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Settings, saved to this plugin's entry in ~/.config/omarchy/shell.json
// through the shell (the same place `omarchy bar set` writes). Omarchy's
// Settings app does not render plugin settings yet, so they live here too.
// Every choice is a chip: Tab moves between them, Enter or Space picks one,
// Esc closes the sheet.
Item {
  id: sheet

  required property var modelRoot
  required property color foreground
  required property color background
  required property string fontFamily
  property Item keyCatcher: null

  readonly property bool open: modelRoot.settingsSheetOpen
  property string status: ""

  visible: open || fade.running
  opacity: open ? 1 : 0
  Behavior on opacity { NumberAnimation { id: fade; duration: Style.duration(open ? 160 : 110); easing.type: Easing.OutCubic } }

  onOpenChanged: if (open) {
    sheet.status = ""
    Qt.callLater(function() { closeButton.forceActiveFocus() })
  }

  function close() {
    modelRoot.settingsSheetOpen = false
    if (sheet.keyCatcher) sheet.keyCatcher.forceActiveFocus()
  }

  function save(changes, label) {
    sheet.status = modelRoot.saveSettings(changes)
      ? "Saved: " + label
      : "Could not save here. Use: omarchy bar set " + modelRoot.moduleName + " <key> <value>"
  }

  Keys.onEscapePressed: sheet.close()

  // A labelled row of mutually exclusive (or, with `toggle`, on/off) chips.
  component ChoiceRow: Column {
    id: row
    property string title: ""
    property string hint: ""
    property var options: []      // [{ value, label }]
    property var current: undefined
    property bool toggle: false
    signal picked(var value, string label)

    width: parent ? parent.width : 0
    spacing: Style.space(6)

    Text {
      visible: row.title !== ""
      textFormat: Text.PlainText
      text: row.title
      color: sheet.foreground
      opacity: 0.6
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
    }

    Flow {
      width: row.width
      spacing: Style.space(6)

      Repeater {
        model: row.options
        delegate: Item {
          id: chip
          required property var modelData
          readonly property bool selected: row.toggle ? row.current === true && modelData.value === true
            : row.current === modelData.value
          implicitWidth: chipLabel.implicitWidth + Style.space(22)
          implicitHeight: Style.space(28)
          activeFocusOnTab: true

          function pick() { row.picked(chip.modelData.value, chip.modelData.label) }

          Keys.onReturnPressed: chip.pick()
          Keys.onEnterPressed: chip.pick()
          Keys.onSpacePressed: chip.pick()
          Keys.onEscapePressed: sheet.close()

          Rectangle {
            anchors.fill: parent
            radius: Style.cornerRadius
            color: chip.selected ? Style.selectedFillFor(sheet.foreground, Commons.Color.accent, Commons.Color.urgent)
              : chipMouse.containsMouse ? Style.hoverFillFor(sheet.foreground, Commons.Color.accent, Commons.Color.urgent)
              : "transparent"
          }
          Rectangle {
            anchors.fill: parent
            radius: Style.cornerRadius
            color: "transparent"
            border.width: chip.activeFocus ? 2 : 1
            border.color: chip.activeFocus || chip.selected ? Commons.Color.accent
              : Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.2)
          }
          Text {
            id: chipLabel
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: (chip.selected ? "✓ " : "") + chip.modelData.label
            color: sheet.foreground
            opacity: chip.selected ? 1 : 0.7
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            font.bold: chip.selected
          }
          MouseArea {
            id: chipMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: { chip.forceActiveFocus(); chip.pick() }
          }

          Accessible.role: row.toggle ? Accessible.CheckBox : Accessible.RadioButton
          Accessible.name: row.title + ": " + chip.modelData.label
          Accessible.checkable: true
          Accessible.checked: chip.selected
          Accessible.onPressAction: chip.pick()
        }
      }
    }

    Text {
      visible: row.hint !== ""
      width: row.width
      wrapMode: Text.WordWrap
      textFormat: Text.PlainText
      text: row.hint
      color: sheet.foreground
      opacity: 0.45
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
    }
  }

  Rectangle {
    anchors.fill: parent
    color: sheet.background
    opacity: 0.72
    MouseArea { anchors.fill: parent; onClicked: sheet.close() }
  }

  BorderSurface {
    id: card
    anchors.horizontalCenter: parent.horizontalCenter
    anchors.top: parent.top
    anchors.topMargin: Style.space(28)
    width: Math.min(parent.width - Style.space(32), Style.space(640))
    // Fit the content; scroll only when the window is too short for it.
    height: Math.min(parent.height - Style.space(56),
      titleRow.height + content.implicitHeight + footerText.implicitHeight + Style.space(68))
    radius: Style.cornerRadius
    color: Qt.rgba(sheet.background.r, sheet.background.g, sheet.background.b, 1)
    borderSpec: Border.flat(Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.25), 1)
    scale: sheet.open ? 1 : 0.97
    Behavior on scale { NumberAnimation { duration: Style.duration(160); easing.type: Easing.Bezier; easing.bezierCurve: Style.easeOut } }

    MouseArea { anchors.fill: parent }

    Item {
      id: titleRow
      x: Style.space(18)
      y: Style.space(16)
      width: parent.width - Style.space(36)
      height: closeButton.implicitHeight

      Text {
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: "Settings"
        color: sheet.foreground
        font.family: sheet.fontFamily
        font.pixelSize: Style.font.body
        font.bold: true
        Accessible.role: Accessible.Heading
        Accessible.name: text
      }

      Button {
        id: closeButton
        anchors.right: parent.right
        text: "✕"
        foreground: sheet.foreground
        fontFamily: sheet.fontFamily
        fontSize: Style.font.caption
        tooltipText: "Close (Esc)"
        activeFocusOnTab: true
        onClicked: sheet.close()
        Keys.onEscapePressed: sheet.close()
      }
    }

    Flickable {
      id: scroller
      anchors.top: titleRow.bottom
      anchors.topMargin: Style.space(12)
      anchors.bottom: footerText.top
      anchors.bottomMargin: Style.space(10)
      x: Style.space(18)
      width: parent.width - Style.space(36)
      clip: true
      contentHeight: content.implicitHeight
      boundsBehavior: Flickable.StopAtBounds
      interactive: contentHeight > height

      Column {
        id: content
        width: scroller.width
        spacing: Style.space(16)

        ChoiceRow {
          title: "Open as"
          hint: sheet.modelRoot.presentation === "app"
            ? "A normal window: it tiles, and your window rules and close-window key apply."
            : sheet.modelRoot.presentation === "window"
              ? "A floating window, centered on the screen."
              : "A panel that drops from the bar icon."
          options: [
            { value: "app", label: "App window" },
            { value: "window", label: "Floating window" },
            { value: "popup", label: "Bar popup" }
          ]
          current: sheet.modelRoot.presentation
          onPicked: function(value, label) { sheet.save({ presentation: value }, "open as " + label) }
        }

        ChoiceRow {
          title: "App launcher"
          hint: sheet.modelRoot.launcherStatus !== ""
            ? "! " + sheet.modelRoot.launcherStatus
            : "Adds \"Skills & MCP\" to the app launcher (a .desktop file in ~/.local/share/applications that this plugin owns and removes when you turn this off)."
          toggle: true
          options: [{ value: true, label: "Show in app launcher" }]
          current: sheet.modelRoot.launcherEntry
          onPicked: function(value, label) {
            var next = !sheet.modelRoot.launcherEntry
            sheet.save({ launcherEntry: next }, next ? "shown in app launcher" : "removed from app launcher")
          }
        }

        ChoiceRow {
          title: "Opens on"
          options: sheet.modelRoot.kindTabs.map(function(tab) { return { value: tab.id, label: tab.label } })
          current: sheet.modelRoot.defaultKindFilter
          onPicked: function(value, label) { sheet.save({ defaultKind: value }, "opens on " + label) }
        }

        ChoiceRow {
          title: "Showing"
          options: sheet.modelRoot.ownerTabs
            .filter(function(tab) { return tab.id !== "unknown" && tab.id !== "inactive" })
            .map(function(tab) { return { value: tab.id, label: tab.label } })
          current: sheet.modelRoot.defaultEvidenceMode
          onPicked: function(value, label) { sheet.save({ defaultEvidence: value }, "showing " + label) }
        }

        ChoiceRow {
          title: "Background rescan"
          hint: "Off still scans at startup, when the window opens, and on Rescan."
          options: [
            { value: 0, label: "Off" },
            { value: 60, label: "Every minute" },
            { value: 300, label: "5 minutes" },
            { value: 900, label: "15 minutes" },
            { value: 3600, label: "Hourly" }
          ]
          current: sheet.modelRoot.refreshIntervalSec
          onPicked: function(value, label) { sheet.save({ refreshIntervalSec: value }, "background rescan " + label.toLowerCase()) }
        }

        ChoiceRow {
          title: "Notify me about"
          hint: "One notification per scan, only for things that are new since the last one."
          toggle: true
          options: [{ value: true, label: "New skills and MCP servers" }]
          current: sheet.modelRoot.notifyNewItems
          onPicked: function() {
            var next = !sheet.modelRoot.notifyNewItems
            sheet.save({ notifyNewItems: next }, next ? "notify about new items" : "no notifications for new items")
          }
        }

        ChoiceRow {
          title: ""
          toggle: true
          options: [{ value: true, label: "New issues" }]
          current: sheet.modelRoot.notifyDiagnostics
          onPicked: function() {
            var next = !sheet.modelRoot.notifyDiagnostics
            sheet.save({ notifyDiagnostics: next }, next ? "notify about new issues" : "no notifications for new issues")
          }
        }

        ChoiceRow {
          title: "Remember search and filters"
          options: [
            { value: "never", label: "Never" },
            { value: "1 minute", label: "1 minute" },
            { value: "5 minutes", label: "5 minutes" },
            { value: "15 minutes", label: "15 minutes" },
            { value: "always", label: "Always" }
          ]
          current: sheet.modelRoot.browseStateRetention
          onPicked: function(value, label) { sheet.save({ browseStateRetention: value }, "remember for " + label.toLowerCase()) }
        }
      }
    }

    Text {
      id: footerText
      anchors.bottom: parent.bottom
      anchors.bottomMargin: Style.space(14)
      x: Style.space(18)
      width: parent.width - Style.space(36)
      wrapMode: Text.WordWrap
      textFormat: Text.PlainText
      text: sheet.status !== "" ? sheet.status
        : sheet.modelRoot.canSaveSettings
          ? "Changes apply at once and are saved to ~/.config/omarchy/shell.json."
          : "Read-only here: set values with omarchy bar set " + sheet.modelRoot.moduleName + " <key> <value>."
      color: sheet.status.indexOf("Could not") === 0 ? Commons.Color.urgent : sheet.foreground
      opacity: sheet.status !== "" ? 0.9 : 0.5
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
      Accessible.role: Accessible.StaticText
      Accessible.name: text
    }
  }
}
