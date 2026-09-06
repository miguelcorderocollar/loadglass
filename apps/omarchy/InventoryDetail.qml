import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Inspector for the currently selected redacted record.
Item {
  id: detail

  required property var modelRoot
  required property color foreground
  required property color background
  required property string fontFamily

  function displayValue(value) {
    return value === undefined || value === null || String(value) === ""
      ? "—" : String(value)
  }

  function statusLabel(value) {
    switch (String(value || "").toLowerCase()) {
    case "present": return "found on disk"
    case "missing": return "source missing"
    case "inaccessible": return "access denied"
    case "available": return "loadable"
    case "effective": return "effective"
    case "configured": return "configured, not verified"
    case "partial": return "partial scan"
    case "invalid": return "invalid"
    case "disabled": return "disabled"
    case "unknown": return "unknown"
    default: return String(value || "")
    }
  }

  function statusExplanation(record) {
    if (!record) return ""
    switch (String(record.status || "").toLowerCase()) {
    case "present": return "The source path exists."
    case "missing": return "The expected source path was not found."
    case "inaccessible": return "The source exists, but the scanner could not read it."
    case "available": return "The scanner parsed this record and found it loadable."
    case "effective": return "This is the selected definition for the current context."
    case "invalid": return "The source could not be parsed or validated."
    case "disabled": return "The client or definition explicitly disables this record."
    case "configured": return "The definition was found, but no runtime connection was checked."
    default: return "This is static inventory evidence, not a runtime connection check."
    }
  }

  implicitHeight: detailSurface.implicitHeight

  BorderSurface {
    id: detailSurface
    anchors.fill: parent
    implicitHeight: detailColumn.implicitHeight + Style.space(20)
    color: detail.background
    borderSpec: Border.flat(detail.foreground, 1)
    radius: Style.cornerRadius

    Column {
      id: detailColumn
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.top: parent.top
      anchors.margins: Style.space(12)
      spacing: Style.space(4)

      Row {
        id: detailHeader
        width: parent.width
        spacing: Style.space(8)

        Image {
          id: omarchyBadge
          visible: detail.modelRoot.selectedRecord !== null
            && detail.modelRoot.selectedRecord.omarchyNative === true
          width: visible ? Style.space(16) : 0
          height: Style.space(16)
          source: visible ? Qt.resolvedUrl("assets/omarchy.png") : ""
          sourceSize.width: Math.round(width * Screen.devicePixelRatio)
          sourceSize.height: Math.round(height * Screen.devicePixelRatio)
          fillMode: Image.PreserveAspectFit
          smooth: true
          Accessible.name: "Omarchy"
          Accessible.description: detail.modelRoot.selectedRecord
            ? detail.modelRoot.selectedRecord.omarchyNativeReason
              || "Verified from the Omarchy default skills root"
            : ""
        }

        Text {
          width: Math.max(0, parent.width - headerActions.implicitWidth
            - omarchyBadge.width - parent.spacing * 2)
          text: detail.modelRoot.selectedRecord
            ? detail.modelRoot.selectedRecord.name
            : "No matching records"
          color: detail.foreground
          font.family: detail.fontFamily
          font.pixelSize: Style.font.subtitle
          font.bold: true
          elide: Text.ElideRight
        }

        Row {
          id: headerActions
          visible: detail.modelRoot.selectedRecord !== null
            && detail.displayValue(detail.modelRoot.selectedRecord.path) !== "—"
          spacing: Style.space(4)

          PanelActionButton {
            visible: detail.modelRoot.selectedRecord
              && detail.modelRoot.selectedRecord.duplicateKind === "copy"
            iconText: "⚠"
            tooltipText: detail.modelRoot.duplicateWarning(detail.modelRoot.selectedRecord)
            foreground: Color.flatColor("yellow", "#e5b94c")
            hoverColor: Color.flatColor("yellow", "#e5b94c")
            fontFamily: detail.fontFamily
            size: Style.space(26)
            focusable: true
            Accessible.name: "Exact copy warning"
            Accessible.description: tooltipText
          }

          PanelActionButton {
            iconText: "⧉"
            tooltipText: "Copy source path (y)"
            foreground: detail.foreground
            hoverColor: detail.foreground
            fontFamily: detail.fontFamily
            size: Style.space(26)
            focusable: true
            Accessible.name: "Copy source path"
            onClicked: detail.modelRoot.copySelectedPath()
          }

          PanelActionButton {
            iconText: detail.modelRoot.pathActionRunning ? detail.modelRoot.actionSpinner : "↗"
            tooltipText: detail.modelRoot.pathActionRunning
              ? "Opening source folder"
              : "Open source folder (e)"
            foreground: detail.foreground
            hoverColor: detail.foreground
            fontFamily: detail.fontFamily
            size: Style.space(26)
            focusable: true
            enabled: !detail.modelRoot.pathActionRunning
            Accessible.name: "Open source folder"
            onClicked: detail.modelRoot.openSelectedPath()
          }
        }
      }

      Text {
        text: detail.modelRoot.selectedRecord
          ? "kind: " + detail.modelRoot.selectedRecord.kind.toUpperCase()
            + "  ·  status: " + detail.statusLabel(detail.modelRoot.selectedRecord.status)
          : "Try another search or clear a facet"
        color: detail.foreground
        opacity: 0.75
        font.family: detail.fontFamily
        font.pixelSize: Style.font.caption
      }

      Text {
        visible: detail.modelRoot.selectedRecord !== null
        text: detail.statusExplanation(detail.modelRoot.selectedRecord)
        color: detail.foreground
        opacity: 0.58
        font.family: detail.fontFamily
        font.pixelSize: Style.font.caption
        wrapMode: Text.WordWrap
        width: parent.width
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Identity"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.identityLabel(detail.modelRoot.selectedRecord) : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
          && detail.modelRoot.selectedRecord.omarchyNative
        label: "Omarchy provenance"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.omarchyNativeReason : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
          && detail.modelRoot.supportedClients(detail.modelRoot.selectedRecord) !== ""
        label: "Supported clients"
        value: detail.modelRoot.supportedClients(detail.modelRoot.selectedRecord)
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Scope"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.scope === "workspace"
            ? "workspace" : "global" : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Status"
        value: detail.statusLabel(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.status : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
          && detail.modelRoot.selectedRecord.kind === "plugin"
        label: "Installation"
        value: detail.modelRoot.selectedRecord && detail.modelRoot.selectedRecord.isInstalled !== false
          ? "Installed plugin"
          : "Marketplace catalog entry"
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
          && detail.modelRoot.selectedRecord.kind === "plugin"
          && detail.modelRoot.selectedRecord.marketplaceName !== ""
        label: "Marketplace"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.marketplaceName : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Origin"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.origin : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Workspace"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.workspace : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Transport"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.transport : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Path"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.path : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
          && detail.modelRoot.selectedRecord.kind === "skill"
          && detail.modelRoot.selectedRecord.locationsText !== ""
        label: detail.modelRoot.selectedRecord
          && detail.modelRoot.selectedRecord.duplicateLocationCount > 1
          ? "Locations (" + detail.modelRoot.selectedRecord.duplicateLocationCount + ")"
          : "Location"
        value: detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.locationsText : ""
        multiline: true
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      Text {
        visible: detail.modelRoot.selectedRecord !== null && detail.modelRoot.selectedRecord.summary !== ""
        text: detail.modelRoot.selectedRecord ? detail.modelRoot.selectedRecord.summary : ""
        color: detail.foreground
        opacity: 0.85
        font.family: detail.fontFamily
        font.pixelSize: Style.font.bodySmall
        wrapMode: Text.WordWrap
        width: parent.width
      }
    }
  }
}
