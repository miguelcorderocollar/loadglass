import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "Keys.js" as KeyTable

// Every key, grouped Browse / Filter / Act / Window, read from the same
// table the key handler uses (Keys.js), so the list cannot drift. Opened
// with `?` or from Settings > Keyboard.
SheetCard {
  id: sheet

  required property var modelRoot
  readonly property var strings: modelRoot.strings

  open: modelRoot.shortcutsOpen
  title: strings.t("keys.title")
  closeLabel: strings.t("sheet.close")
  cardWidth: Style.space(520)
  onCloseRequested: modelRoot.shortcutsOpen = false

  Column {
    width: parent.width
    spacing: Style.space(14)

    Repeater {
      model: KeyTable.groups
      delegate: Column {
        required property var modelData
        width: parent.width
        spacing: Style.space(6)

        Text {
          textFormat: Text.PlainText
          text: sheet.strings.t(KeyTable.groupLabels[modelData])
          color: sheet.foreground
          opacity: 0.55
          font.family: sheet.fontFamily
          font.pixelSize: Style.font.caption
          font.bold: true
        }

        Repeater {
          model: KeyTable.inGroup(modelData)
          delegate: Item {
            required property var modelData
            width: parent.width
            height: Math.max(cap.implicitHeight, label.implicitHeight)

            KeyCap {
              id: cap
              keys: modelData.keys
              foreground: sheet.foreground
              fontFamily: sheet.fontFamily
            }
            Text {
              id: label
              x: Style.space(64)
              width: parent.width - x
              anchors.verticalCenter: parent.verticalCenter
              textFormat: Text.PlainText
              text: sheet.strings.t(modelData.describe)
              color: sheet.foreground
              font.family: sheet.fontFamily
              font.pixelSize: Style.font.caption
              elide: Text.ElideRight
            }
          }
        }
      }
    }
  }
}
