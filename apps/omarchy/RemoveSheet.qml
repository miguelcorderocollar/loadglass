import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Remove: choose where. One row per place the record lives, with the
// method that will be used. Each checked row runs its own `loadglass
// manage …` terminal, which shows the plan and asks first. A row that
// already includes others (the skills CLI removes the copy every agent
// reads) checks them too. Places no command reaches say why instead.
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
  property var checked: ({})

  open: modelRoot.removeSheetOpen
  title: record ? strings.t("remove.title").arg(record.name) : ""
  closeLabel: strings.t("sheet.close")
  cardWidth: Style.space(600)
  onCloseRequested: modelRoot.removeSheetOpen = false

  onOpenChanged: if (open) {
    // One place: it is the obvious choice. Several: the person picks.
    var enabled = sheet.modelRoot.removePlaces(sheet.record).filter(function(place) { return place.enabled })
    var next = {}
    if (enabled.length === 1) next[enabled[0].key] = true
    sheet.checked = next
  }

  function coveredBy(place) {
    if (!place || place.key.indexOf("unlink:") !== 0) return null
    for (var i = 0; i < sheet.places.length; i++)
      if (sheet.places[i].covers === "unlink" && sheet.checked[sheet.places[i].key]) return sheet.places[i]
    return null
  }
  function isChecked(place) { return !!sheet.checked[place.key] || sheet.coveredBy(place) !== null }
  function toggle(place) {
    if (!place.enabled || sheet.coveredBy(place) !== null) return
    var next = {}
    for (var key in sheet.checked) next[key] = sheet.checked[key]
    next[place.key] = !next[place.key]
    sheet.checked = next
  }
  readonly property var steps: sheet.places.filter(function(place) {
    return place.enabled && !!sheet.checked[place.key] && sheet.coveredBy(place) === null
  }).map(function(place) { return { args: place.args, runLabel: place.runLabel } })
  readonly property int placeCount: sheet.places.filter(function(place) {
    return place.enabled && sheet.isChecked(place)
  }).length

  function confirm() {
    if (sheet.steps.length === 0 || sheet.modelRoot.manageRunning) return
    var steps = sheet.steps
    sheet.modelRoot.removeSheetOpen = false
    sheet.modelRoot.runManageSequence(steps)
  }

  Keys.onReturnPressed: sheet.confirm()
  Keys.onEnterPressed: sheet.confirm()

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
        opacity: modelData.enabled ? 1 : 0.6

        Keys.onSpacePressed: sheet.toggle(modelData)

        Rectangle {
          anchors.fill: parent
          radius: Style.cornerRadius
          color: placeRow.isOn ? Qt.alpha(Commons.Color.urgent, 0.08)
            : rowMouse.containsMouse && placeRow.modelData.enabled ? Qt.alpha(sheet.foreground, 0.05) : "transparent"
          border.width: placeRow.activeFocus ? 2 : 1
          border.color: placeRow.activeFocus ? Commons.Color.accent
            : placeRow.isOn ? Qt.alpha(Commons.Color.urgent, 0.5) : Qt.alpha(sheet.foreground, 0.14)
        }

        // Checkbox, or a dash where nothing can be removed.
        Rectangle {
          id: box
          x: Style.space(10)
          anchors.verticalCenter: parent.verticalCenter
          width: Style.space(16)
          height: width
          radius: Style.space(3)
          color: placeRow.isOn ? Commons.Color.urgent : "transparent"
          border.width: placeRow.modelData.enabled ? 1.5 : 0
          border.color: placeRow.isOn ? Commons.Color.urgent : Qt.alpha(sheet.foreground, 0.5)
          Text {
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: placeRow.isOn ? "✓" : placeRow.modelData.enabled ? "" : "—"
            color: placeRow.isOn ? sheet.background : sheet.foreground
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
            text: !placeRow.modelData.enabled ? sheet.strings.t("remove.cannot").arg(placeRow.modelData.reason)
              : placeRow.cover ? sheet.strings.t("remove.included")
              : placeRow.modelData.method
            color: sheet.foreground
            opacity: 0.55
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            wrapMode: Text.WordWrap
          }
        }

        MouseArea {
          id: rowMouse
          anchors.fill: parent
          hoverEnabled: true
          enabled: placeRow.modelData.enabled
          cursorShape: Qt.PointingHandCursor
          onClicked: { placeRow.forceActiveFocus(); sheet.toggle(placeRow.modelData) }
        }

        Accessible.role: Accessible.CheckBox
        Accessible.name: rowColumn.children[0].text + ", " + placeRow.modelData.where
        Accessible.checkable: placeRow.modelData.enabled
        Accessible.checked: placeRow.isOn
        Accessible.onPressAction: sheet.toggle(placeRow.modelData)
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
          sheet.modelRoot.removeSheetOpen = false
          sheet.modelRoot.agentSheetMode = "toggle"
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
      onClicked: sheet.closeRequested()
    }
    Button {
      id: removeButton
      anchors.right: parent.right
      text: sheet.strings.tn("remove.confirm", sheet.placeCount).arg(Commons.I18n.formatNumber(sheet.placeCount))
      bordered: true
      foreground: Commons.Color.urgent
      accent: Commons.Color.urgent
      background: Qt.alpha(Commons.Color.urgent, 0.16)
      fontFamily: sheet.fontFamily
      fontSize: Style.font.bodySmall
      enabled: sheet.steps.length > 0 && !sheet.modelRoot.manageRunning
      opacity: enabled ? 1 : 0.5
      tooltipText: sheet.strings.t("remove.confirmTooltip")
      onClicked: sheet.confirm()
    }
  }
}
