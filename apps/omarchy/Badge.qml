import QtQuick
import qs.Commons
import qs.Commons as Commons

// A subtle state badge: a tinted pill with a glyph and a word, used instead
// of bare "Yes"/"No" text. Tones: ok (green ✓), muted (grey ✕), warn
// (amber ⚠), danger (red), accent.
Rectangle {
  id: badge

  property string text: ""
  property string tone: "muted"
  // Defaults to the tone's glyph; "" for none.
  property string glyph: tone === "ok" ? "✓" : tone === "warn" || tone === "danger" ? "⚠" : tone === "muted" ? "✕" : ""
  property color foreground: Commons.Color.foreground
  property string fontFamily: Style.font.family

  readonly property color toneColor: tone === "ok" ? Commons.Color.flatColor("green", "#6fba7a")
    : tone === "warn" ? Commons.Color.flatColor("yellow", "#d6b25e")
    : tone === "danger" ? Commons.Color.urgent
    : tone === "accent" ? Commons.Color.accent
    : Qt.rgba(foreground.r, foreground.g, foreground.b, 0.62)

  implicitWidth: label.implicitWidth + Style.space(12)
  implicitHeight: label.implicitHeight + Style.space(4)
  width: implicitWidth
  height: implicitHeight
  radius: height / 2
  color: Qt.alpha(badge.toneColor, badge.tone === "muted" ? 0.10 : 0.14)
  border.width: 1
  border.color: Qt.alpha(badge.toneColor, 0.35)

  Text {
    id: label
    anchors.centerIn: parent
    textFormat: Text.PlainText
    text: (badge.glyph !== "" ? badge.glyph + " " : "") + badge.text
    color: badge.toneColor
    font.family: badge.fontFamily
    font.pixelSize: Style.font.caption
  }

  Accessible.role: Accessible.StaticText
  Accessible.name: badge.text
}
