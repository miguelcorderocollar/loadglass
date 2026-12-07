import QtQuick
import Quickshell
import Quickshell.Io
import "Settings.js" as SettingsLib

// This plugin's entry in ~/.config/omarchy/shell.json, kept current by
// watching the file. The shell hands plugins a copy of the bar config but
// refreshes it only when plugins or widgets change, so a setting saved from
// the Settings sheet or `omarchy bar set` would otherwise apply only after a
// restart. Only the one entry is kept; the rest of the file is ignored.
Item {
  id: root

  required property string moduleName
  // Used until the file has been read, or when it cannot be parsed.
  property var fallbackBarConfig: null

  property var fileEntry: null
  readonly property var entry: fileEntry !== null
    ? fileEntry
    : SettingsLib.entryFor(root.fallbackBarConfig, root.moduleName)

  readonly property string path: {
    var configHome = String(Quickshell.env("XDG_CONFIG_HOME") || "")
    var home = String(Quickshell.env("HOME") || "")
    return (configHome !== "" ? configHome : home + "/.config") + "/omarchy/shell.json"
  }

  FileView {
    id: file
    path: root.path
    watchChanges: true
    blockLoading: false
    onFileChanged: file.reload()
    onLoaded: {
      try {
        var text = file.text()
        // shell.json is a small hand-edited file; refuse anything absurd.
        if (text.length > 2 * 1024 * 1024) { root.fileEntry = null; return }
        var parsed = JSON.parse(text)
        root.fileEntry = parsed && parsed.bar ? SettingsLib.entryFor(parsed.bar, root.moduleName) : null
      } catch (error) {
        root.fileEntry = null
      }
    }
    onLoadFailed: root.fileEntry = null
  }
}
