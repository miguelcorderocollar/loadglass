import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Remove: choose where. One row per place the record lives, with the
// method that will be used; one place per run, like the desktop app. The
// chosen row runs one `loadglass manage …` terminal, which shows the plan
// and asks first. A row that already includes others (the skills CLI
// removes the copy every agent reads) marks them as included. Places no
// command reaches say why, or offer to open the folder.
SheetCard {
  id: sheet

  required property var modelRoot
  property var iconForClient: function() { return "" }

  readonly property var strings: modelRoot.strings
  readonly property var record: modelRoot.selectedRecord
  readonly property var places: {
    sheet.modelRoot.recordsRevision
    return sheet.open ? sheet.modelRoot.removePlaces(sheet.record) : []
  }
  property string chosenKey: ""

  open: modelRoot.removeSheetOpen
  title: record ? strings.t("remove.title").arg(record.name) : ""
  closeLabel: strings.t("sheet.close")
  cardWidth: Style.space(600)
  onCloseRequested: modelRoot.removeSheetOpen = false

  onOpenChanged: if (open) {
    // One place: it is the obvious choice. Several: the person picks.
    var enabled = sheet.modelRoot.removePlaces(sheet.record).filter(function(place) { return place.enabled })
    sheet.chosenKey = enabled.length === 1 ? enabled[0].key : ""
  }

  function coveredBy(place) {
    if (!place || place.key.indexOf("unlink:") !== 0) return null
    for (var i = 0; i < sheet.places.length; i++)
      if (sheet.places[i].covers === "unlink" && sheet.places[i].key === sheet.chosenKey) return sheet.places[i]
    return null
  }
  function isChecked(place) { return place.key === sheet.chosenKey || sheet.coveredBy(place) !== null }
  function choose(place) {
    if (!place.enabled) return
    sheet.chosenKey = place.key
  }
  readonly property var chosen: {
    for (var i = 0; i < sheet.places.length; i++)
      if (sheet.places[i].enabled && sheet.places[i].key === sheet.chosenKey) return sheet.places[i]
    return null
  }

  // Runs only from the Remove button (click, or Enter while it has focus).
  function confirm() {
    if (!sheet.chosen || sheet.modelRoot.manageRunning) return
    var place = sheet.chosen
    sheet.modelRoot.removeSheetOpen = false
    sheet.modelRoot.runManage(place.args, place.runLabel)
  }

  Column {
    width: parent.width
    spacing: Style.space(10)

    Text {
      width: parent.width
      textFormat: Text.PlainText
      text: sheet.strings.t("remove.intro")
      color: sheet.foreground
      opacity: 0.6
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
      wrapMode: Text.WordWrap
    }

    Repeater {
      model: sheet.places
      delegate: Item {
        id: placeRow
        required property var modelData
        required property int index
        readonly property bool isOn: sheet.isChecked(modelData)
        readonly property var cover: sheet.coveredBy(modelData)
        width: parent.width
        height: Math.max(Style.space(44), rowColumn.implicitHeight + Style.space(14))
        activeFocusOnTab: modelData.enabled
        opacity: modelData.enabled || modelData.openFolder ? 1 : 0.6

        Keys.onSpacePressed: sheet.choose(modelData)

        Rectangle {
          anchors.fill: parent
          radius: Style.cornerRadius
          color: placeRow.isOn ? Qt.alpha(Commons.Color.urgent, 0.08)
            : rowMouse.containsMouse && placeRow.modelData.enabled ? Qt.alpha(sheet.foreground, 0.05) : "transparent"
          border.width: placeRow.activeFocus ? 2 : 1
          border.color: placeRow.activeFocus ? Commons.Color.accent
            : placeRow.isOn ? Qt.alpha(Commons.Color.urgent, 0.5) : Qt.alpha(sheet.foreground, 0.14)
        }

        // Radio, or a dash where nothing can be removed.
        Rectangle {
          id: box
          x: Style.space(10)
          anchors.verticalCenter: parent.verticalCenter
          width: Style.space(16)
          height: width
          radius: width / 2
          color: "transparent"
          border.width: placeRow.modelData.enabled ? 1.5 : 0
          border.color: placeRow.isOn ? Commons.Color.urgent : Qt.alpha(sheet.foreground, 0.5)
          Rectangle {
            anchors.centerIn: parent
            visible: placeRow.isOn
            width: parent.width - Style.space(7)
            height: width
            radius: width / 2
            color: Commons.Color.urgent
          }
          Text {
            anchors.centerIn: parent
            visible: !placeRow.modelData.enabled
            textFormat: Text.PlainText
            text: "—"
            color: sheet.foreground
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            font.bold: true
          }
        }

        Row {
          id: icons
          x: box.x + box.width + Style.space(10)
          anchors.verticalCenter: parent.verticalCenter
          spacing: Style.space(2)
          Repeater {
            model: placeRow.modelData.clients.slice(0, 4)
            delegate: AgentIcon {
              required property var modelData
              clientId: String(modelData)
              iconForClient: sheet.iconForClient
              foreground: sheet.foreground
              fontFamily: sheet.fontFamily
              label: sheet.modelRoot.clientLabel(modelData)
              markSize: Style.space(16)
              hitSize: Style.space(22)
            }
          }
          // The agents past four, as "+N" with their names on hover.
          Text {
            id: moreAgents
            readonly property var rest: placeRow.modelData.clients.slice(4)
            visible: rest.length > 0
            anchors.verticalCenter: parent.verticalCenter
            leftPadding: Style.space(2)
            textFormat: Text.PlainText
            text: "+" + Commons.I18n.formatNumber(rest.length)
            color: sheet.foreground
            opacity: 0.7
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            MouseArea { id: moreMouse; anchors.fill: parent; hoverEnabled: true }
            PanelToolTip {
              visible: moreMouse.containsMouse
              text: moreAgents.rest.map(function(client) { return sheet.modelRoot.clientLabel(client) }).join(", ")
            }
          }
        }

        Column {
          id: rowColumn
          x: icons.x + icons.width + Style.space(10)
          width: parent.width - x - Style.space(10)
          anchors.verticalCenter: parent.verticalCenter
          spacing: Style.space(2)

          Text {
            width: parent.width
            textFormat: Text.PlainText
            text: placeRow.modelData.clients.length > 1
              ? sheet.strings.t("remove.everyAgent").arg(Commons.I18n.formatNumber(placeRow.modelData.clients.length))
              : placeRow.modelData.clients.length === 1 ? sheet.modelRoot.clientLabel(placeRow.modelData.clients[0]) : ""
            color: sheet.foreground
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.bodySmall
            elide: Text.ElideRight
          }
          Text {
            width: parent.width
            textFormat: Text.PlainText
            text: placeRow.modelData.where
            color: sheet.foreground
            opacity: 0.65
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            elide: Text.ElideMiddle
          }
          Text {
            width: parent.width
            visible: text !== ""
            textFormat: Text.PlainText
            text: placeRow.modelData.openFolder ? sheet.strings.t("remove.noCommand")
              : !placeRow.modelData.enabled ? sheet.strings.t("remove.cannot").arg(placeRow.modelData.reason)
              : placeRow.cover ? sheet.strings.t("remove.included")
              : placeRow.modelData.method
            color: sheet.foreground
            opacity: 0.55
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            wrapMode: Text.WordWrap
          }
          // No command: open the folder to delete it by hand.
          Text {
            visible: placeRow.modelData.openFolder === true
            textFormat: Text.PlainText
            text: sheet.strings.t("menu.openFolder") + "…"
            color: Commons.Color.accent
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            font.underline: folderMouse.containsMouse
            z: 2
            MouseArea {
              id: folderMouse
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: {
                // Closing the sheet empties `places` and destroys this row,
                // so open the folder first and close through a local.
                var model = sheet.modelRoot
                model.openSelectedPath()
                model.removeSheetOpen = false
              }
            }
            Accessible.role: Accessible.Button
            Accessible.name: text
          }
        }

        MouseArea {
          id: rowMouse
          anchors.fill: parent
          z: -1
          hoverEnabled: true
          enabled: placeRow.modelData.enabled
          cursorShape: Qt.PointingHandCursor
          onClicked: { placeRow.forceActiveFocus(); sheet.choose(placeRow.modelData) }
        }

        Accessible.role: Accessible.RadioButton
        Accessible.name: rowColumn.children[0].text + ", " + placeRow.modelData.where
        Accessible.checkable: placeRow.modelData.enabled
        Accessible.checked: placeRow.isOn
        Accessible.onPressAction: sheet.choose(placeRow.modelData)
      }
    }

    // The reversible alternative, when an agent can just turn it off.
    Text {
      width: parent.width
      visible: sheet.open && sheet.modelRoot.switchClients(sheet.record).length > 0
      textFormat: Text.PlainText
      text: sheet.strings.t("remove.insteadTurnOff")
      color: Commons.Color.accent
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
      font.underline: insteadMouse.containsMouse
      wrapMode: Text.WordWrap
      MouseArea {
        id: insteadMouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: {
          var model = sheet.modelRoot
          model.removeSheetOpen = false
          model.agentSheetMode = "toggle"
        }
      }
      Accessible.role: Accessible.Button
      Accessible.name: text
    }

    // What else goes with it.
    Text {
      width: parent.width
      visible: text !== ""
      textFormat: Text.PlainText
      text: sheet.modelRoot.removeEffect(sheet.record)
      color: Commons.Color.flatColor("yellow", "#d6b25e")
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
      wrapMode: Text.WordWrap
    }
  }

  footer: Item {
    width: parent ? parent.width : 0
    height: removeButton.implicitHeight

    Button {
      anchors.right: removeButton.left
      anchors.rightMargin: Style.space(8)
      text: sheet.strings.t("remove.cancel")
      foreground: sheet.foreground
      fontFamily: sheet.fontFamily
      fontSize: Style.font.bodySmall
      focusable: true
      onClicked: sheet.closeRequested()
    }
    Button {
      id: removeButton
      anchors.right: parent.right
      text: sheet.strings.t("remove.run")
      bordered: true
      foreground: Commons.Color.urgent
      accent: Commons.Color.urgent
      background: Qt.alpha(Commons.Color.urgent, 0.16)
      fontFamily: sheet.fontFamily
      fontSize: Style.font.bodySmall
      enabled: !!sheet.chosen && !sheet.modelRoot.manageRunning
      opacity: enabled ? 1 : 0.5
      focusable: true
      tooltipText: sheet.strings.t("remove.confirmTooltip")
      onClicked: sheet.confirm()
    }
  }
}
