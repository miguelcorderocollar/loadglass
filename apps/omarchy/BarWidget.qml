import QtQuick
import qs.Commons
import qs.Ui

BarWidget {
  id: root
  moduleName: "miguelcorderocollar.loadglass"

  readonly property bool opened: panelLoader.item ? panelLoader.item.opened === true : false
  readonly property bool popoutSwitchClosing: panelLoader.item
    ? panelLoader.item.popoutSwitchClosing === true
    : false

  function open(payloadJson) {
    if (panelLoader.item && panelLoader.item.open) panelLoader.item.open(payloadJson)
  }

  function close() {
    if (panelLoader.item && panelLoader.item.close) panelLoader.item.close()
  }

  // The popup drops from this icon, so this widget's own panel shows it.
  // The app and floating windows belong to the shell's panel instance (the
  // one keybindings, the app launcher, and `shell summon` reach): toggling
  // it here keeps a single window with a single browse state.
  function toggle() {
    var panel = panelLoader.item
    var shell = root.bar ? root.bar.shell : null
    if (panel && panel.presentation !== "popup" && shell && typeof shell.toggle === "function"
        && shell.toggle(root.moduleName, "{}"))
      return
    if (panel && panel.toggle) panel.toggle()
  }

  function closeForPopoutSwitch() {
    if (panelLoader.item && panelLoader.item.closeForPopoutSwitch)
      panelLoader.item.closeForPopoutSwitch()
  }

  function refresh() {
    if (panelLoader.item && panelLoader.item.refresh) panelLoader.item.refresh()
  }

  function injectPanel() {
    if (!panelLoader.item) return
    panelLoader.item.bar = root.bar
    panelLoader.item.settings = root.settings
    panelLoader.item.anchorItem = button
    panelLoader.item.hostWidget = root
  }

  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight

  onBarChanged: injectPanel()
  onSettingsChanged: injectPanel()

  Loader {
    id: panelLoader
    active: true
    source: Qt.resolvedUrl("Panel.qml")
    visible: false
    onLoaded: {
      root.injectPanel()
      Qt.callLater(root.injectPanel)
    }
  }

  BarIconButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    // Bar icons are Nerd Font glyphs, like the built-in widgets, so they follow
    // the bar font, color, and optical sizing. md-circle_half_full turned a
    // quarter left is the Loadglass porthole: a window filled to the load line.
    // While a scan runs the glyph becomes a braille spinner (unrotated).
    readonly property bool scanning: panelLoader.item ? panelLoader.item.scanning : false
    text: scanning ? panelLoader.item.spinner : "\u{F1396}"
    textRotation: scanning ? 0 : -90
    tooltipText: panelLoader.item ? panelLoader.item.tooltip : "Loadglass"

    onPressed: function(buttonCode) {
      if (buttonCode === Qt.LeftButton) root.toggle()
      else if (buttonCode === Qt.MiddleButton) root.refresh()
    }
  }
}
