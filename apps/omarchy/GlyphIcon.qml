import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// A Nerd Font icon centred on its ink, not its line box, in a fixed square:
// glyphs such as the magnifier or the clock otherwise sit a few pixels high.
Item {
  id: icon

  property string glyph: ""
  property color color: Commons.Color.foreground
  property string fontFamily: Style.font.family
  property int size: Style.space(14)

  implicitWidth: size
  implicitHeight: size

  OpticalGlyph {
    anchors.fill: parent
    text: icon.glyph
    color: icon.color
    fontFamily: icon.fontFamily
    fontSize: icon.size
    paintedSize: icon.size
  }
}
