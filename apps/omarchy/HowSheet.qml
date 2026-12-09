import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// "How to turn it off…": the agent's own instruction when no command can
// do it, with Copy, or the exact steps in that agent's app. Never a fake
// button.
SheetCard {
  id: sheet

  required property var modelRoot

  readonly property var strings: modelRoot.strings
  readonly property var record: modelRoot.selectedRecord
  readonly property var info: open ? modelRoot.howToTurnOff(record) : null
  readonly property var steps: info && info.steps ? info.steps : null

  open: modelRoot.howSheetOpen
  title: steps ? steps.title : record ? strings.t("how.title").arg(record.name) : ""
  closeLabel: strings.t("sheet.close")
  cardWidth: Style.space(520)
  onCloseRequested: modelRoot.howSheetOpen = false

  Column {
    width: parent.width
    spacing: Style.space(10)

    Text {
      width: parent.width
      visible: text !== ""
      textFormat: Text.PlainText
      text: sheet.steps ? sheet.steps.reason : sheet.info && sheet.info.file !== ""
        ? sheet.strings.t("how.inFile").arg(sheet.info.file) : ""
      color: sheet.foreground
      opacity: 0.6
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
      wrapMode: Text.WordWrap
    }

    // The instruction, in a quiet card with Copy.
    Rectangle {
      width: parent.width
      visible: !!sheet.info && sheet.info.how !== ""
      height: visible ? howText.implicitHeight + Style.space(20) : 0
      radius: Style.cornerRadius
      color: Qt.alpha(sheet.foreground, 0.05)
      border.color: Qt.alpha(sheet.foreground, 0.10)
      border.width: 1

      Text {
        id: howText
        x: Style.space(10)
        y: Style.space(10)
        width: parent.width - x - copyButton.width - Style.space(16)
        textFormat: Text.PlainText
        text: sheet.info ? sheet.info.how : ""
        color: sheet.foreground
        font.family: sheet.fontFamily
        font.pixelSize: Style.font.caption
        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
      }

      Button {
        id: copyButton
        anchors.right: parent.right
        anchors.rightMargin: Style.space(6)
        anchors.top: parent.top
        anchors.topMargin: Style.space(6)
        text: sheet.strings.t("how.copy")
        bordered: true
        foreground: sheet.foreground
        fontFamily: sheet.fontFamily
        fontSize: Style.font.caption
        onClicked: sheet.modelRoot.copyText(sheet.info.how, sheet.strings.t("action.copiedInstruction"))
      }
    }

    // Steps in the agent's own app.
    Repeater {
      model: sheet.steps ? sheet.steps.steps : []
      delegate: Item {
        required property var modelData
        required property int index
        width: parent.width
        height: stepText.implicitHeight

        Text {
          id: stepNumber
          width: Style.space(18)
          textFormat: Text.PlainText
          text: Commons.I18n.formatNumber(index + 1)
          color: Commons.Color.accent
          font.family: sheet.fontFamily
          font.pixelSize: Style.font.caption
          font.bold: true
        }
        Text {
          id: stepText
          x: stepNumber.width + Style.space(4)
          width: parent.width - x
          textFormat: Text.PlainText
          text: modelData
          color: sheet.foreground
          font.family: sheet.fontFamily
          font.pixelSize: Style.font.caption
          wrapMode: Text.WordWrap
        }
      }
    }

    Text {
      width: parent.width
      visible: text !== ""
      textFormat: Text.PlainText
      text: sheet.steps ? sheet.steps.note : ""
      color: Commons.Color.flatColor("yellow", "#d6b25e")
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
      wrapMode: Text.WordWrap
    }
  }
}
