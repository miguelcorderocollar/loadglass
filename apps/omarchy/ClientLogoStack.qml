import QtQuick
import qs.Commons

// Compact overlapping client identity marks used wherever a record can belong
// to more than one installed client.
Item {
  id: logoStack

  required property var identities
  required property var iconForClient
  required property color foreground
  required property string fontFamily

  property int maxVisible: 5
  property int markSize: Style.space(14)
  property int overlap: Style.space(7)

  readonly property int visibleCount: Math.min(maxVisible, identities.length)
  readonly property int overflowCount: Math.max(0, identities.length - maxVisible)
  readonly property int naturalWidth: identities.length === 0
    ? 0
    : markSize + Math.max(0, visibleCount - 1 + (overflowCount > 0 ? 1 : 0)) * overlap

  implicitWidth: naturalWidth
  implicitHeight: markSize
  width: visible ? naturalWidth : 0
  height: markSize

  Accessible.name: identities.join(", ")
  Accessible.description: "Installed client identities"

  Repeater {
    model: logoStack.visibleCount

    delegate: Item {
      required property int index
      x: index * logoStack.overlap
      width: logoStack.markSize
      height: logoStack.markSize
      z: logoStack.visibleCount - index

      Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: "transparent"
        border.color: logoStack.foreground
        border.width: 1
        opacity: 0.44
      }

      Image {
        id: clientImage
        anchors.fill: parent
        anchors.margins: Style.space(1)
        source: logoStack.iconForClient(logoStack.identities[index])
        sourceSize.width: Math.round(width * Screen.devicePixelRatio)
        sourceSize.height: Math.round(height * Screen.devicePixelRatio)
        fillMode: Image.PreserveAspectFit
        smooth: true
      }

      Text {
        anchors.fill: parent
        visible: clientImage.status !== Image.Ready
        text: String(logoStack.identities[index]).charAt(0).toUpperCase()
        color: logoStack.foreground
        font.family: logoStack.fontFamily
        font.pixelSize: Style.font.caption
        font.bold: true
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
      }

      Accessible.name: String(logoStack.identities[index])
      Accessible.description: "Installed client"
    }
  }

  Rectangle {
    visible: logoStack.overflowCount > 0
    x: logoStack.visibleCount * logoStack.overlap
    width: logoStack.markSize
    height: logoStack.markSize
    radius: width / 2
    z: 0
    color: Qt.rgba(logoStack.foreground.r, logoStack.foreground.g,
      logoStack.foreground.b, 0.18)
    border.color: logoStack.foreground
    border.width: 1
    opacity: 0.82

    Text {
      anchors.fill: parent
      text: "+" + logoStack.overflowCount
      color: logoStack.foreground
      font.family: logoStack.fontFamily
      font.pixelSize: Style.font.caption
      font.bold: true
      horizontalAlignment: Text.AlignHCenter
      verticalAlignment: Text.AlignVCenter
    }

    Accessible.name: logoStack.overflowCount + " more installed clients"
  }
}
