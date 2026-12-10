import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// The inspector's ⋯ menu: every secondary action for the selected record,
// in three groups (change, open, danger) split by separators. Remove is
// last and red. ↑↓ (or j k) move, Enter or Space runs, Esc or `.` closes.
// Shortcuts show on the right only while the key row is on.
FocusScope {
  id: menu

  required property var modelRoot
  required property var items
  required property color foreground
  required property color background
  required property string fontFamily
  property Item keyCatcher: null

  // false: the inspector's menu under ⋯; true: the one a right-click on
  // a list row opens at the pointer. One of the two is open at a time.
  property bool atPointer: false
  readonly property bool open: modelRoot.actionsMenuOpen
    && (modelRoot.actionsMenuAt !== null && modelRoot.actionsMenuAt !== undefined) === atPointer
  property int currentIndex: 0

  visible: open
  width: Style.space(240)
  height: visible ? column.implicitHeight + Style.space(12) : 0

  onOpenChanged: {
    if (open) {
      menu.currentIndex = 0
      Qt.callLater(function() { menu.forceActiveFocus() })
    } else if (menu.keyCatcher) {
      menu.keyCatcher.forceActiveFocus()
    }
  }

  function close() { modelRoot.actionsMenuOpen = false }
  function run(index) {
    if (index >= 0 && index < menu.items.length) modelRoot.runMenuItem(menu.items[index])
  }
  function move(delta) {
    if (menu.items.length === 0) return
    menu.currentIndex = (menu.currentIndex + delta + menu.items.length) % menu.items.length
  }

  Keys.onPressed: function(event) {
    if (event.key === Qt.Key_Escape || event.text === ".") { menu.close(); event.accepted = true }
    else if (event.key === Qt.Key_Down || event.text === "j" || event.key === Qt.Key_Tab) { menu.move(1); event.accepted = true }
    else if (event.key === Qt.Key_Up || event.text === "k" || event.key === Qt.Key_Backtab) { menu.move(-1); event.accepted = true }
    else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
      menu.run(menu.currentIndex)
      event.accepted = true
    } else {
      // Any other key: the menu stays in charge until it closes.
      event.accepted = true
    }
  }

  // A click anywhere else closes it.
  MouseArea {
    parent: menu.open && menu.parent ? menu.parent : menu
    anchors.fill: parent
    z: 39
    enabled: menu.open
    visible: menu.open
    onPressed: function(mouse) { menu.close(); mouse.accepted = true }
  }

  BorderSurface {
    anchors.fill: parent
    radius: Style.cornerRadius
    color: Qt.rgba(menu.background.r, menu.background.g, menu.background.b, 1)
    borderSpec: Border.flat(Qt.alpha(menu.foreground, 0.25), 1)
  }

  Column {
    id: column
    x: Style.space(6)
    y: Style.space(6)
    width: menu.width - Style.space(12)

    Repeater {
      model: menu.items
      delegate: Column {
        id: entry
        required property var modelData
        required property int index
        readonly property bool firstOfGroup: index > 0 && menu.items[index - 1].group !== modelData.group
        readonly property bool current: menu.currentIndex === index
        width: column.width

        // Separator between groups.
        Item {
          visible: entry.firstOfGroup
          width: parent.width
          height: visible ? Style.space(9) : 0
          Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            height: 1
            color: menu.foreground
            opacity: 0.12
          }
        }

        Item {
          width: parent.width
          height: Style.space(30)

          Rectangle {
            anchors.fill: parent
            radius: Style.cornerRadius
            color: entry.current
              ? (entry.modelData.danger ? Qt.alpha(Commons.Color.urgent, 0.16)
                : Style.selectedFillFor(menu.foreground, Commons.Color.accent, Commons.Color.urgent))
              : "transparent"
          }

          Text {
            anchors.left: parent.left
            anchors.leftMargin: Style.space(10)
            anchors.right: keyText.visible ? keyText.left : parent.right
            anchors.rightMargin: Style.space(8)
            anchors.verticalCenter: parent.verticalCenter
            textFormat: Text.PlainText
            text: entry.modelData.label
            color: entry.modelData.danger ? Commons.Color.urgent : menu.foreground
            font.family: menu.fontFamily
            font.pixelSize: Style.font.bodySmall
            font.bold: entry.current
            elide: Text.ElideRight
          }

          Text {
            id: keyText
            visible: menu.modelRoot.showKeyHints && String(entry.modelData.keys || "") !== ""
            anchors.right: parent.right
            anchors.rightMargin: Style.space(10)
            anchors.verticalCenter: parent.verticalCenter
            textFormat: Text.PlainText
            text: String(entry.modelData.keys || "")
            color: menu.foreground
            opacity: 0.45
            font.family: menu.fontFamily
            font.pixelSize: Style.font.caption
          }

          MouseArea {
            id: itemMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onEntered: menu.currentIndex = entry.index
            onClicked: menu.run(entry.index)
          }

          PanelToolTip {
            visible: entry.current && String(entry.modelData.tooltip || "") !== "" && itemMouse.containsMouse
            text: menu.modelRoot.strings.t("manage.asksFirst").arg(String(entry.modelData.tooltip || ""))
          }

          Accessible.role: Accessible.MenuItem
          Accessible.name: entry.modelData.label
          Accessible.onPressAction: menu.run(entry.index)
        }
      }
    }
  }
}
