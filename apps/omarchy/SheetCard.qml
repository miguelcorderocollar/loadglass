import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// The frame every small sheet shares: a dimmed backdrop (a click on it
// closes), a card with a title and ✕, and a body that scrolls with a visible
// scrollbar when the window is too short for it. Esc closes.
FocusScope {
  id: sheet

  required property bool open
  required property color foreground
  required property color background
  required property string fontFamily
  property string title: ""
  property string closeLabel: "Close"
  property int cardWidth: Style.space(560)
  property Item keyCatcher: null
  // Below the body, outside the scroll (buttons).
  property alias footer: footerSlot.data
  default property alias content: body.data
  signal closeRequested()

  visible: open || fade.running
  opacity: open ? 1 : 0
  Behavior on opacity { NumberAnimation { id: fade; duration: Style.duration(sheet.open ? 160 : 110); easing.type: Easing.OutCubic } }

  onOpenChanged: {
    if (open) Qt.callLater(function() { sheet.forceActiveFocus() })
    else if (sheet.keyCatcher) sheet.keyCatcher.forceActiveFocus()
  }

  Keys.onEscapePressed: sheet.closeRequested()

  Rectangle {
    anchors.fill: parent
    color: sheet.background
    opacity: 0.72
    MouseArea { anchors.fill: parent; onClicked: sheet.closeRequested() }
  }

  BorderSurface {
    id: card
    anchors.horizontalCenter: parent.horizontalCenter
    anchors.top: parent.top
    anchors.topMargin: Style.space(28)
    width: Math.min(parent.width - Style.space(32), sheet.cardWidth)
    height: Math.min(parent.height - Style.space(56),
      titleRow.height + body.childrenRect.height + footerSlot.childrenRect.height + Style.space(64))
    radius: Style.cornerRadius
    color: Qt.rgba(sheet.background.r, sheet.background.g, sheet.background.b, 1)
    borderSpec: Border.flat(Qt.alpha(sheet.foreground, 0.25), 1)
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
        anchors.left: parent.left
        anchors.right: closeButton.left
        anchors.rightMargin: Style.space(8)
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: sheet.title
        color: sheet.foreground
        font.family: sheet.fontFamily
        font.pixelSize: Style.font.body
        font.bold: true
        elide: Text.ElideRight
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
        tooltipText: sheet.closeLabel + " (Esc)"
        Accessible.name: sheet.closeLabel
        onClicked: sheet.closeRequested()
      }
    }

    Flickable {
      id: scroller
      anchors.top: titleRow.bottom
      anchors.topMargin: Style.space(12)
      anchors.bottom: footerSlot.top
      anchors.bottomMargin: footerSlot.childrenRect.height > 0 ? Style.space(12) : 0
      x: Style.space(18)
      width: parent.width - Style.space(36)
      clip: true
      contentWidth: width
      contentHeight: body.childrenRect.height
      boundsBehavior: Flickable.StopAtBounds
      interactive: contentHeight > height
      ScrollBar.vertical: ScrollBar {
        policy: scroller.contentHeight > scroller.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
      }

      Item {
        id: body
        // Room for the scrollbar is always kept, so a scrollbar appearing
        // never reflows the content.
        width: scroller.width - Style.space(12)
        height: childrenRect.height
      }
    }

    Item {
      id: footerSlot
      x: Style.space(18)
      anchors.bottom: parent.bottom
      anchors.bottomMargin: Style.space(16)
      width: parent.width - Style.space(36)
      height: childrenRect.height
    }
  }
}
