import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Compact overlapping client identity marks used wherever a record can belong
// to more than one installed client.
Item {
  id: logoStack

  required property var identities
  required property var iconForClient
  required property color foreground
  required property string fontFamily

  // The panel's Translations, for accessible names.
  property var strings: null
  function tr(key) { return logoStack.strings ? logoStack.strings.t(key) : key }

  // Clients that have this item off while others still load it: drawn
  // faded, with `offTip(client)` ("Off in Codex") on hover.
  property var dimmed: []
  property var offTip: null

  property int maxVisible: 5
  property int markSize: Style.space(16)
  property int overlap: Style.space(7)

  readonly property color chipBackground: Qt.rgba(
    Commons.Color.background.r, Commons.Color.background.g, Commons.Color.background.b, 1)

  readonly property int visibleCount: Math.min(maxVisible, identities.length)
  readonly property int overflowCount: Math.max(0, identities.length - maxVisible)
  readonly property int naturalWidth: identities.length === 0
    ? 0
    : markSize + Math.max(0, visibleCount - 1) * overlap
      + (overflowCount > 0 ? Style.space(3) + overflowMetrics.advanceWidth : 0)

  implicitWidth: naturalWidth
  implicitHeight: markSize
  width: visible ? naturalWidth : 0
  height: markSize

  TextMetrics {
    id: overflowMetrics
    font.family: logoStack.fontFamily
    font.pixelSize: Style.font.caption
    text: "+" + Commons.I18n.formatNumber(logoStack.overflowCount)
  }

  Accessible.name: identities.join(", ")
  Accessible.description: logoStack.tr("a11y.clients")

  Repeater {
    model: logoStack.visibleCount

    delegate: Item {
      id: mark
      required property int index
      readonly property bool off: (logoStack.dimmed || []).indexOf(String(logoStack.identities[index])) >= 0
      x: index * logoStack.overlap
      width: logoStack.markSize
      height: logoStack.markSize
      z: logoStack.visibleCount - index
      opacity: off ? 0.3 : 1

      HoverHandler { id: markHover; enabled: mark.off }
      PanelToolTip {
        visible: mark.off && markHover.hovered && typeof logoStack.offTip === "function"
        text: visible ? logoStack.offTip(String(logoStack.identities[mark.index])) : ""
      }

      Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: logoStack.chipBackground
        // Letter marks (clients without a logo) get a hairline ring so they
        // read as chips next to the logo marks instead of floating glyphs.
        border.width: clientImage.status === Image.Ready ? 0 : 1
        border.color: Qt.rgba(logoStack.foreground.r, logoStack.foreground.g, logoStack.foreground.b, 0.35)
      }

      Image {
        id: clientImage
        anchors.fill: parent
        anchors.margins: Style.space(2)
        source: logoStack.iconForClient(logoStack.identities[index])
        sourceSize.width: Math.round(width * Screen.devicePixelRatio)
        sourceSize.height: Math.round(height * Screen.devicePixelRatio)
        fillMode: Image.PreserveAspectFit
        smooth: true
      }

      Text {
        anchors.fill: parent
        visible: clientImage.status !== Image.Ready
        textFormat: Text.PlainText
        text: String(logoStack.identities[index]).charAt(0).toUpperCase()
        color: logoStack.foreground
        font.family: logoStack.fontFamily
        font.pixelSize: Math.max(8, Math.round(logoStack.markSize * 0.55))
        font.bold: true
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
      }

      Accessible.name: off && typeof logoStack.offTip === "function"
        ? logoStack.offTip(String(logoStack.identities[index])) : String(logoStack.identities[index])
      Accessible.description: logoStack.tr("a11y.client")
    }
  }

  Text {
    visible: logoStack.overflowCount > 0
    x: (logoStack.visibleCount - 1) * logoStack.overlap + logoStack.markSize + Style.space(3)
    height: logoStack.markSize
    text: "+" + Commons.I18n.formatNumber(logoStack.overflowCount)
    color: logoStack.foreground
    opacity: 0.6
    font.family: logoStack.fontFamily
    font.pixelSize: Style.font.caption
    verticalAlignment: Text.AlignVCenter
    textFormat: Text.PlainText
    Accessible.name: logoStack.strings
      ? logoStack.strings.tn("a11y.moreClients", logoStack.overflowCount).arg(Commons.I18n.formatNumber(logoStack.overflowCount))
      : "+" + logoStack.overflowCount
  }
}
