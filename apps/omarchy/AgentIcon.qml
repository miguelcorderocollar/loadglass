import QtQuick
import QtQuick.Effects
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// One agent as an icon only, with its name in a tooltip. An agent that has
// the item turned off shows faded and grey ("Codex · off"). The hit target
// is larger than the mark so a row of them stays easy to click.
Item {
  id: icon

  required property string clientId
  required property var iconForClient
  required property color foreground
  required property string fontFamily
  // Tooltip and accessible name; the client id when empty.
  property string label: ""
  property bool off: false
  property bool selected: false
  property bool clickable: false
  property int markSize: Style.space(20)
  property int hitSize: Style.space(32)
  // Extra tooltip line, e.g. "via the shared ~/.agents folder".
  property string note: ""
  readonly property bool hovered: mouse.containsMouse
  signal clicked()

  readonly property string name: icon.label !== "" ? icon.label : icon.clientId
  readonly property string tooltipText: (icon.off ? icon.name + " · " + icon.offWord : icon.name)
    + (icon.note !== "" ? "\n" + icon.note : "")
  // The word for "off", from the caller (translated).
  property string offWord: "off"

  implicitWidth: hitSize
  implicitHeight: hitSize

  // The selected one gets a tinted circle; hover a lighter one.
  Rectangle {
    anchors.centerIn: parent
    width: icon.markSize + Style.space(8)
    height: width
    radius: width / 2
    color: icon.selected ? Qt.alpha(Commons.Color.accent, 0.18)
      : mouse.containsMouse && icon.clickable ? Qt.alpha(icon.foreground, 0.08) : "transparent"
    Behavior on color { ColorAnimation { duration: Style.duration(120); easing.type: Easing.OutCubic } }
  }

  Item {
    id: mark
    anchors.centerIn: parent
    width: icon.markSize
    height: icon.markSize
    opacity: icon.off ? 0.35 : 1
    layer.enabled: icon.off
    layer.effect: MultiEffect { saturation: -1 }

    // A disc behind the logo: several marks are light
    // glyphs made for a dark chip.
    Rectangle {
      anchors.fill: parent
      radius: width / 2
      color: Qt.rgba(Commons.Color.background.r, Commons.Color.background.g, Commons.Color.background.b, 1)
      visible: logo.status === Image.Ready
    }

    Image {
      id: logo
      anchors.fill: parent
      anchors.margins: Style.space(2)
      source: icon.iconForClient(icon.clientId)
      sourceSize.width: Math.round(width * Screen.devicePixelRatio)
      sourceSize.height: Math.round(height * Screen.devicePixelRatio)
      fillMode: Image.PreserveAspectFit
      smooth: true
    }

    // Agents without a logo get a letter in a hairline ring.
    Rectangle {
      anchors.fill: parent
      visible: logo.status !== Image.Ready
      radius: width / 2
      color: "transparent"
      border.width: 1
      border.color: Qt.alpha(icon.foreground, 0.35)

      Text {
        anchors.centerIn: parent
        textFormat: Text.PlainText
        text: icon.name.charAt(0).toUpperCase()
        color: icon.foreground
        font.family: icon.fontFamily
        font.pixelSize: Math.max(8, Math.round(icon.markSize * 0.55))
        font.bold: true
      }
    }
  }

  // Accent underline for the selected one.
  Rectangle {
    visible: icon.selected
    anchors.horizontalCenter: parent.horizontalCenter
    anchors.bottom: parent.bottom
    width: icon.markSize
    height: Math.max(2, Style.space(2))
    radius: height / 2
    color: Commons.Color.accent
  }

  MouseArea {
    id: mouse
    anchors.fill: parent
    hoverEnabled: true
    // A plain icon lets clicks through (a list row selects underneath).
    acceptedButtons: icon.clickable ? Qt.LeftButton : Qt.NoButton
    cursorShape: icon.clickable ? Qt.PointingHandCursor : Qt.ArrowCursor
    onClicked: if (icon.clickable) icon.clicked()
  }

  PanelToolTip {
    visible: mouse.containsMouse
    text: icon.tooltipText
  }

  Accessible.role: icon.clickable ? Accessible.Button : Accessible.Graphic
  Accessible.name: icon.tooltipText
  Accessible.checkable: icon.clickable && icon.selected
  Accessible.checked: icon.selected
}
