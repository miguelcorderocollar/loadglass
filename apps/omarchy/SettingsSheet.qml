import QtQuick
import QtQuick.Controls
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
  // The list's client logo lookup; agents without a logo get a letter mark.
  property var iconForClient: function(client) { return "" }

  readonly property var strings: modelRoot.strings
  readonly property bool open: modelRoot.settingsSheetOpen
  property string status: ""

  visible: open || fade.running
  opacity: open ? 1 : 0
  Behavior on opacity { NumberAnimation { id: fade; duration: Style.duration(open ? 160 : 110); easing.type: Easing.OutCubic } }

  onOpenChanged: if (open) {
    sheet.status = ""
    modelRoot.loadAgents()
    Qt.callLater(function() { closeButton.forceActiveFocus() })
  }

  function close() {
    modelRoot.settingsSheetOpen = false
    if (sheet.keyCatcher) sheet.keyCatcher.forceActiveFocus()
  }

  // Status keeps parts, so it follows a language switch: the row's title
  // and the picked option are looked up again by key.
  property bool statusFailed: false
  property string statusTitleKey: ""
  property string statusValueKey: ""
  readonly property string statusText: sheet.status === "" ? ""
    : sheet.statusFailed ? sheet.strings.t("settings.saveFailed").arg("omarchy bar set " + modelRoot.moduleName + " <key> <value>")
    : sheet.strings.t("settings.saved").arg(sheet.strings.t(sheet.statusTitleKey)).arg(sheet.strings.t(sheet.statusValueKey))

  function save(changes, titleKey, valueKey) {
    sheet.statusFailed = !modelRoot.saveSettings(changes)
    sheet.statusTitleKey = titleKey
    sheet.statusValueKey = valueKey
    sheet.status = "saved"
  }

  Keys.onEscapePressed: sheet.close()

  // Back from the shortcuts list (opened from here): keys return here.
  Connections {
    target: sheet.modelRoot
    function onShortcutsOpenChanged() {
      if (sheet.open && !sheet.modelRoot.shortcutsOpen) Qt.callLater(function() { closeButton.forceActiveFocus() })
    }
  }

  // A group heading: Appearance, Start-up, Agents, Scanning, Keyboard.
  component GroupTitle: Column {
    property string text: ""
    width: parent ? parent.width : 0
    spacing: Style.space(6)
    topPadding: Style.space(4)
    Text {
      textFormat: Text.PlainText
      text: parent.text
      color: sheet.foreground
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.bodySmall
      font.bold: true
      Accessible.role: Accessible.Heading
      Accessible.name: text
    }
    Rectangle { width: parent.width; height: 1; color: sheet.foreground; opacity: 0.12 }
  }

  // A labelled row of mutually exclusive (or, with `toggle`, on/off) chips.
  component ChoiceRow: Column {
    id: row
    property string title: ""
    property string hint: ""
    property var options: []      // [{ value, label, key }]
    property var current: undefined
    property bool toggle: false
    signal picked(var value, string key)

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

          function pick() { row.picked(chip.modelData.value, String(chip.modelData.key || "")) }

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

  // One agent: its logo and name; selected (✓) while it is shown. Picking
  // it hides or shows it again through `loadglass agents`.
  component AgentChip: Item {
    id: agentChip
    required property var modelData
    readonly property bool shown: !modelData.hidden
    readonly property bool busy: sheet.modelRoot.agentsRunning
    implicitWidth: agentRow.implicitWidth + Style.space(18)
    implicitHeight: Style.space(28)
    activeFocusOnTab: true
    opacity: busy ? 0.6 : 1

    function pick() {
      if (!agentChip.busy) sheet.modelRoot.setAgentHidden(agentChip.modelData.id, agentChip.shown)
    }

    Keys.onReturnPressed: agentChip.pick()
    Keys.onEnterPressed: agentChip.pick()
    Keys.onSpacePressed: agentChip.pick()
    Keys.onEscapePressed: sheet.close()

    Rectangle {
      anchors.fill: parent
      radius: Style.cornerRadius
      color: agentChip.shown ? Style.selectedFillFor(sheet.foreground, Commons.Color.accent, Commons.Color.urgent)
        : agentMouse.containsMouse ? Style.hoverFillFor(sheet.foreground, Commons.Color.accent, Commons.Color.urgent)
        : "transparent"
    }
    Rectangle {
      anchors.fill: parent
      radius: Style.cornerRadius
      color: "transparent"
      border.width: agentChip.activeFocus ? 2 : 1
      border.color: agentChip.activeFocus || agentChip.shown ? Commons.Color.accent
        : Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.2)
    }
    Row {
      id: agentRow
      anchors.centerIn: parent
      spacing: Style.space(6)

      Item {
        width: Style.space(14)
        height: Style.space(14)
        anchors.verticalCenter: parent.verticalCenter
        opacity: agentChip.shown ? 1 : 0.45
        Image {
          id: agentLogo
          anchors.fill: parent
          source: sheet.iconForClient(agentChip.modelData.id)
          sourceSize.width: Math.round(width * Screen.devicePixelRatio)
          sourceSize.height: Math.round(height * Screen.devicePixelRatio)
          fillMode: Image.PreserveAspectFit
          smooth: true
        }
        Text {
          anchors.fill: parent
          visible: agentLogo.status !== Image.Ready
          textFormat: Text.PlainText
          text: String(agentChip.modelData.name || agentChip.modelData.id).charAt(0).toUpperCase()
          color: sheet.foreground
          font.family: sheet.fontFamily
          font.pixelSize: Style.space(9)
          font.bold: true
          horizontalAlignment: Text.AlignHCenter
          verticalAlignment: Text.AlignVCenter
        }
      }
      Text {
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: (agentChip.shown ? "✓ " : "") + String(agentChip.modelData.name || agentChip.modelData.id)
        color: sheet.foreground
        opacity: agentChip.shown ? 1 : 0.6
        font.family: sheet.fontFamily
        font.pixelSize: Style.font.caption
        font.bold: agentChip.shown
        font.strikeout: !agentChip.shown
      }
    }
    MouseArea {
      id: agentMouse
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: agentChip.busy ? Qt.BusyCursor : Qt.PointingHandCursor
      onClicked: { agentChip.forceActiveFocus(); agentChip.pick() }
    }

    Accessible.role: Accessible.CheckBox
    Accessible.name: sheet.strings.t("settings.agents") + ": " + String(agentChip.modelData.name || agentChip.modelData.id)
    Accessible.checkable: true
    Accessible.checked: agentChip.shown
    Accessible.onPressAction: agentChip.pick()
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
        text: sheet.strings.t("settings.title")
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
        tooltipText: sheet.strings.t("sheet.close") + " (Esc)"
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
      readonly property bool overflows: contentHeight > height + 1
      // A visible scrollbar whenever there is more below or above.
      ScrollBar.vertical: ScrollBar {
        policy: scroller.overflows ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
      }

      Column {
        id: content
        width: scroller.width - (scroller.overflows ? Style.space(14) : 0)
        spacing: Style.space(16)

        GroupTitle { text: sheet.strings.t("settings.group.appearance") }

        ChoiceRow {
          title: sheet.strings.t("settings.openAs")
          hint: sheet.modelRoot.presentation === "app" ? sheet.strings.t("settings.openAsAppHint")
            : sheet.modelRoot.presentation === "window" ? sheet.strings.t("settings.openAsWindowHint")
            : sheet.strings.t("settings.openAsPopupHint")
          options: [
            { value: "app", key: "settings.app", label: sheet.strings.t("settings.app") },
            { value: "window", key: "settings.window", label: sheet.strings.t("settings.window") },
            { value: "popup", key: "settings.popup", label: sheet.strings.t("settings.popup") }
          ]
          current: sheet.modelRoot.presentation
          onPicked: function(value, key) { sheet.save({ presentation: value }, "settings.openAs", key) }
        }

        ChoiceRow {
          title: sheet.strings.t("settings.launcher")
          hint: sheet.modelRoot.launcherStatus !== ""
            ? "! " + sheet.modelRoot.launcherStatus
            : sheet.strings.t("settings.launcherHint")
          toggle: true
          options: [{ value: true, label: sheet.strings.t("settings.launcherShow") }]
          current: sheet.modelRoot.launcherEntry
          onPicked: function() {
            var next = !sheet.modelRoot.launcherEntry
            sheet.save({ launcherEntry: next }, "settings.launcher", next ? "settings.on" : "settings.off")
          }
        }

        GroupTitle { text: sheet.strings.t("settings.group.startup") }

        ChoiceRow {
          title: sheet.strings.t("settings.opensOn")
          options: sheet.modelRoot.kindTabs.map(function(tab) {
            return { value: tab.id, key: "kind.tab." + tab.id, label: tab.label }
          })
          current: sheet.modelRoot.defaultKindFilter
          onPicked: function(value, key) { sheet.save({ defaultKind: value }, "settings.opensOn", key) }
        }

        ChoiceRow {
          title: sheet.strings.t("settings.showing")
          options: sheet.modelRoot.ownerTabs
            .filter(function(tab) { return tab.id !== "unknown" && tab.id !== "inactive" })
            .map(function(tab) { return { value: tab.id, key: "owner.tab." + tab.id, label: tab.label } })
          current: sheet.modelRoot.defaultEvidenceMode
          onPicked: function(value, key) { sheet.save({ defaultEvidence: value }, "settings.showing", key) }
        }

        ChoiceRow {
          title: sheet.strings.t("settings.remember")
          options: [
            { value: "never", key: "settings.never", label: sheet.strings.t("settings.never") },
            { value: "1 minute", key: "settings.minutes1", label: sheet.strings.t("settings.minutes1") },
            { value: "5 minutes", key: "settings.minutes5", label: sheet.strings.t("settings.minutes5") },
            { value: "15 minutes", key: "settings.minutes15", label: sheet.strings.t("settings.minutes15") },
            { value: "always", key: "settings.always", label: sheet.strings.t("settings.always") }
          ]
          current: sheet.modelRoot.browseStateRetention
          onPicked: function(value, key) { sheet.save({ browseStateRetention: value }, "settings.remember", key) }
        }

        // First-run welcome (WelcomeSheet.qml), opened again on demand.
        ChoiceRow {
          title: sheet.strings.t("welcome.settingsRow")
          options: [{ value: "show", label: sheet.strings.t("welcome.showAgain") }]
          current: ""
          onPicked: function() { sheet.modelRoot.showWelcome() }
        }
        GroupTitle { text: sheet.strings.t("settings.group.agents") }

        // Agents shown everywhere (ADR-021): a CLI preference shared with
        // the TUI and desktop app. Only installed agents (and any still
        // hidden, so it can be shown again): one not installed has nothing
        // to hide.
        Column {
          id: agentsSection
          width: parent.width
          spacing: Style.space(6)
          readonly property var installed: sheet.modelRoot.agentRows.filter(function(row) { return row.detected || row.hidden })

          Item {
            width: parent.width
            height: Math.max(agentsTitle.implicitHeight, showAllButton.visible ? showAllButton.implicitHeight : 0)
            Text {
              id: agentsTitle
              anchors.verticalCenter: parent.verticalCenter
              textFormat: Text.PlainText
              text: sheet.strings.t("settings.agents")
              color: sheet.foreground
              opacity: 0.6
              font.family: sheet.fontFamily
              font.pixelSize: Style.font.caption
            }
            Button {
              id: showAllButton
              anchors.right: parent.right
              anchors.verticalCenter: parent.verticalCenter
              visible: sheet.modelRoot.agentsHiddenCount > 0
              text: sheet.strings.t("settings.agentsShowAll")
              foreground: sheet.foreground
              fontFamily: sheet.fontFamily
              fontSize: Style.font.caption
              activeFocusOnTab: true
              enabled: !sheet.modelRoot.agentsRunning
              onClicked: sheet.modelRoot.showAllAgents()
            }
          }

          Flow {
            width: parent.width
            spacing: Style.space(6)
            Repeater {
              model: agentsSection.installed
              delegate: AgentChip {}
            }
          }

          Text {
            width: parent.width
            wrapMode: Text.WordWrap
            textFormat: Text.PlainText
            text: sheet.modelRoot.agentsRunning
                ? sheet.modelRoot.agentsSpinner + "  " + sheet.strings.t(sheet.modelRoot.agentsStep === "save"
                  ? "settings.agentsSaving" : "settings.agentsLoading")
              : sheet.modelRoot.agentsError !== ""
                ? sheet.strings.t("settings.agentsFailed").arg(sheet.modelRoot.agentsError)
              : sheet.strings.t("settings.agentsHint")
            color: sheet.modelRoot.agentsError !== "" && !sheet.modelRoot.agentsRunning
              ? Commons.Color.urgent : sheet.foreground
            opacity: sheet.modelRoot.agentsError !== "" ? 0.9 : 0.45
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            Accessible.role: Accessible.StaticText
            Accessible.name: text
          }
        }

        GroupTitle { text: sheet.strings.t("settings.group.scanning") }

        ChoiceRow {
          title: sheet.strings.t("settings.rescan")
          hint: sheet.strings.t("settings.rescanHint")
          options: [
            { value: 0, key: "settings.off", label: sheet.strings.t("settings.off") },
            { value: 60, key: "settings.everyMinute", label: sheet.strings.t("settings.everyMinute") },
            { value: 300, key: "settings.minutes5", label: sheet.strings.t("settings.minutes5") },
            { value: 900, key: "settings.minutes15", label: sheet.strings.t("settings.minutes15") },
            { value: 3600, key: "settings.hourly", label: sheet.strings.t("settings.hourly") }
          ]
          current: sheet.modelRoot.refreshIntervalSec
          onPicked: function(value, key) { sheet.save({ refreshIntervalSec: value }, "settings.rescan", key) }
        }

        ChoiceRow {
          title: sheet.strings.t("settings.notify")
          hint: sheet.strings.t("settings.notifyHint")
          toggle: true
          options: [{ value: true, label: sheet.strings.t("settings.notifyItems") }]
          current: sheet.modelRoot.notifyNewItems
          onPicked: function() {
            var next = !sheet.modelRoot.notifyNewItems
            sheet.save({ notifyNewItems: next }, "settings.notifyItems", next ? "settings.on" : "settings.off")
          }
        }

        ChoiceRow {
          title: ""
          toggle: true
          options: [{ value: true, label: sheet.strings.t("settings.notifyIssues") }]
          current: sheet.modelRoot.notifyDiagnostics
          onPicked: function() {
            var next = !sheet.modelRoot.notifyDiagnostics
            sheet.save({ notifyDiagnostics: next }, "settings.notifyIssues", next ? "settings.on" : "settings.off")
          }
        }


        GroupTitle { text: sheet.strings.t("settings.group.updates") }

        // New-version check: saved by the CLI in ~/.config/loadglass/config.toml,
        // shared with the desktop app and the TUI. Off unless turned on here.
        ChoiceRow {
          readonly property var check: sheet.modelRoot.versionCheck
          readonly property bool locked: check.unsupported || check.disabledReason === "environment"
            || check.disabledReason === "packager"
          title: ""
          hint: {
            var c = check
            if (c.running) return c.spinner + " " + sheet.strings.t("version.checking")
            if (c.unsupported) return sheet.strings.t("version.unsupported")
            if (c.errorKey !== "") return "! " + sheet.strings.t(c.errorKey).arg(c.errorDetail)
            if (c.disabledReason === "environment") return sheet.strings.t("version.offEnv")
            if (c.disabledReason === "packager") return sheet.strings.t("version.offPackager").arg(c.explanation)
            if (!c.enabled) return sheet.strings.t("settings.versionCheckHint")
            if (c.status === "available") return sheet.strings.t("version.available").arg(c.latestVersion)
            if (c.status === "skipped") return sheet.strings.t("version.skipped").arg(c.latestVersion)
            if (c.status === "upToDate") return sheet.strings.t("version.upToDate").arg(c.currentVersion)
            if (c.status === "error") return sheet.strings.t("version.couldNotCheck")
            return sheet.strings.t("settings.versionCheckHint")
          }
          toggle: true
          options: [{ value: true, label: sheet.strings.t("settings.versionCheck") }]
          current: check.enabled
          onPicked: function() {
            if (check.running || locked) return
            check.setEnabled(!check.enabled)
          }
        }

        GroupTitle { text: sheet.strings.t("settings.group.keyboard") }

        ChoiceRow {
          title: ""
          hint: sheet.strings.t("settings.keyHintsHint")
          toggle: true
          options: [{ value: true, label: sheet.strings.t("settings.keyHints") }]
          current: sheet.modelRoot.showKeyHints
          onPicked: function() {
            var next = !sheet.modelRoot.showKeyHints
            sheet.save({ showKeyHints: next }, "settings.keyHints", next ? "settings.on" : "settings.off")
          }
        }

        ChoiceRow {
          title: ""
          options: [{ value: "keys", label: sheet.strings.t("settings.shortcuts") }]
          current: ""
          onPicked: function() { sheet.modelRoot.shortcutsOpen = true }
        }
      }
    }

    // Fade edges: more above, more below.
    Rectangle {
      anchors.left: scroller.left
      anchors.right: scroller.right
      anchors.top: scroller.top
      height: Style.space(16)
      visible: scroller.overflows && scroller.contentY > 1
      gradient: Gradient {
        GradientStop { position: 0; color: Qt.rgba(sheet.background.r, sheet.background.g, sheet.background.b, 1) }
        GradientStop { position: 1; color: Qt.rgba(sheet.background.r, sheet.background.g, sheet.background.b, 0) }
      }
    }
    Rectangle {
      anchors.left: scroller.left
      anchors.right: scroller.right
      anchors.bottom: scroller.bottom
      height: Style.space(16)
      visible: scroller.overflows && scroller.contentY + scroller.height < scroller.contentHeight - 1
      gradient: Gradient {
        GradientStop { position: 0; color: Qt.rgba(sheet.background.r, sheet.background.g, sheet.background.b, 0) }
        GradientStop { position: 1; color: Qt.rgba(sheet.background.r, sheet.background.g, sheet.background.b, 1) }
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
      text: sheet.status !== "" ? sheet.statusText
        : sheet.modelRoot.canSaveSettings
          ? sheet.strings.t("settings.footer").arg("~/.config/omarchy/shell.json")
          : sheet.strings.t("settings.readOnly").arg("omarchy bar set " + sheet.modelRoot.moduleName + " <key> <value>")
      color: sheet.status !== "" && sheet.statusFailed ? Commons.Color.urgent : sheet.foreground
      opacity: sheet.status !== "" ? 0.9 : 0.5
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
      Accessible.role: Accessible.StaticText
      Accessible.name: text
    }
  }
}
