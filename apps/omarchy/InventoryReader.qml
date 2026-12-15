import QtQuick
import QtQuick.Controls
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// The skill reader: a skill's files beside the list. The CLI lists and
// reads them (SkillReader.qml); this pane only draws its answer. Markdown
// renders with Qt's MarkdownText (Source shows the text), code is coloured
// by the CLI's token classes in the theme's colours, images show as images,
// and binaries and very large files get a card. Secrets arrive masked;
// clicking one reads the file again with them shown.
Item {
  id: view

  required property var modelRoot
  required property color foreground
  required property color background
  required property string fontFamily
  property Item keyCatcher: null

  readonly property var reader: modelRoot.reader
  readonly property var strings: modelRoot.strings
  readonly property var file: reader.file
  readonly property string kind: file ? String(file.kind || "") : ""
  readonly property color mutedColor: Qt.alpha(foreground, 0.55)
  readonly property color lineColor: Qt.alpha(foreground, 0.12)
  // Markdown shows rendered; m (or the button) shows its source.
  property bool sourceMode: false
  // The file rail; ☰ hides it. Below the rail's width the header has a
  // picker instead, so the text keeps the whole pane.
  property bool treeShown: true
  property bool pickerOpen: false
  readonly property bool railFits: width >= Style.space(560)
  readonly property bool railVisible: railFits && treeShown

  // Very long Markdown renders as source: one Text with 500 KB of rich text
  // would stall the shell.
  readonly property int renderLimit: 150000

  onFileChanged: if (view.kind !== "markdown") view.sourceMode = false

  function toggleSource() {
    if (view.kind === "markdown") view.sourceMode = !view.sourceMode
  }

  // Paths the reader can open, in tree order: files and links that stay
  // inside the folder.
  readonly property var readable: {
    var list = []
    var entries = view.reader.entries || []
    for (var i = 0; i < entries.length; i++) {
      var entry = entries[i]
      if (entry.kind === "file" || (entry.kind === "link" && entry.inside === true)) list.push(String(entry.path))
    }
    return list
  }

  // [ and ]: the previous or next file.
  function stepFile(delta) {
    if (view.readable.length === 0) return
    var at = view.readable.indexOf(view.reader.path)
    var next = at < 0 ? 0 : Math.max(0, Math.min(view.readable.length - 1, at + delta))
    if (view.readable[next] !== view.reader.path) view.openFile(view.readable[next])
  }

  function openFile(path) {
    view.pickerOpen = false
    view.sourceMode = false
    view.reader.read(path, false)
    if (view.keyCatcher) view.keyCatcher.forceActiveFocus()
  }

  // ↑↓ in the one-pane layout scroll the text instead of the hidden list.
  function scrollBy(lines) {
    var target = linesView.visible ? linesView : markdownFlick.visible ? markdownFlick : null
    if (!target) return
    var step = Style.font.bodySmall * 1.6 * 3 * lines
    target.contentY = Math.max(0, Math.min(Math.max(0, target.contentHeight - target.height), target.contentY + step))
  }

  // ---- Sizes, names, and text.

  function formatSize(bytes) {
    var value = Number(bytes) || 0
    if (value < 1024) return view.strings.t("reader.bytes").arg(Commons.I18n.formatNumber(value))
    if (value < 1024 * 1024) return view.strings.t("reader.kb").arg(Commons.I18n.formatNumber(Math.round(value / 102.4) / 10, 1))
    return view.strings.t("reader.mb").arg(Commons.I18n.formatNumber(Math.round(value / 104857.6) / 10, 1))
  }

  function baseName(path) {
    var parts = String(path || "").split("/")
    return parts[parts.length - 1]
  }

  function sizeOf(path) {
    var entries = view.reader.entries || []
    for (var i = 0; i < entries.length; i++)
      if (entries[i].path === path && entries[i].size !== undefined) return entries[i].size
    return -1
  }

  // The real path of a file of the skill: its folder is SKILL.md's.
  function absolutePath(path) {
    var record = view.modelRoot.readerRecord
    var skillFile = record ? String(record.path || "") : ""
    var folder = skillFile.replace(/\/[^\/]*$/, "")
    return folder !== "" ? folder + (path !== "" ? "/" + path : "") : ""
  }

  function lineText(segments) {
    var text = ""
    for (var i = 0; i < (segments ? segments.length : 0); i++) text += String(segments[i].text || "")
    return text
  }

  // Markdown body: the lines after the frontmatter, joined. Images become
  // links (they open in the reader) and raw <img> tags are dropped, so
  // rendering never fetches anything.
  readonly property string markdownBody: {
    if (view.kind !== "markdown" || !view.file.lines) return ""
    var lines = view.file.lines
    // bodyLine: the index of the first line after the frontmatter.
    var start = view.file.frontmatter && view.file.frontmatter.bodyLine > 0 ? view.file.frontmatter.bodyLine : 0
    var out = []
    var fence = ""
    var linkColor = view.hex(Commons.Color.accent)
    for (var i = start; i < lines.length; i++) {
      var line = view.lineText(lines[i])
      var marker = /^\s{0,3}(`{3,}|~{3,})/.exec(line)
      if (marker && (fence === "" || marker[1].charAt(0) === fence.charAt(0))) {
        fence = fence === "" ? marker[1] : ""
        out.push(line)
        continue
      }
      if (fence !== "") { out.push(line); continue }
      // Outside code spans only: links in the theme's accent (rich text
      // ignores linkColor), images as links, no raw <img>.
      var parts = line.split("`")
      for (var p = 0; p < parts.length; p += 2) {
        parts[p] = parts[p]
          .replace(/<img\b[^>]*>/gi, "")
          .replace(/(!?)\[([^\]]*)\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)/g, function(all, bang, label, href) {
            var text = bang === "!" ? "▣ " + (label !== "" ? label : href) : label
            return "<a href=\"" + href.replace(/"/g, "%22") + "\"><font color=\"" + linkColor + "\">" + text + "</font></a>"
          })
      }
      out.push(parts.join("`"))
    }
    return out.join("\n")
  }
  readonly property bool renderMarkdown: view.kind === "markdown" && !view.sourceMode
    && view.markdownBody.length <= view.renderLimit

  // A link in rendered Markdown: web links open in the browser, links to
  // another file of the skill open here.
  function followLink(link) {
    var target = String(link || "")
    if (/^https?:\/\//i.test(target)) { Qt.openUrlExternally(target); return }
    if (/^[a-z][a-z0-9+.-]*:/i.test(target) || target.charAt(0) === "#") return
    target = target.replace(/[#?].*$/, "")
    try { target = decodeURIComponent(target) } catch (error) { /* keep as written */ }
    var base = view.reader.path.indexOf("/") >= 0 ? view.reader.path.replace(/\/[^\/]*$/, "").split("/") : []
    var parts = target.charAt(0) === "/" ? [] : base
    var steps = target.split("/")
    for (var i = 0; i < steps.length; i++) {
      if (steps[i] === "" || steps[i] === ".") continue
      if (steps[i] === "..") parts.pop()
      else parts.push(steps[i])
    }
    var path = parts.join("/")
    if (path !== "") view.openFile(path)
  }

  // ---- Token colours from the theme's palette (colors.toml), each kept
  // only when it reads on this background; otherwise a theme colour that does.

  property var themePalette: ({})
  FileView {
    id: themeColors
    path: Commons.Color.currentThemePath + "/colors.toml"
    watchChanges: true
    onFileChanged: reload()
    onLoaded: {
      var named = {}
      var lines = String(themeColors.text() || "").split("\n")
      for (var i = 0; i < lines.length; i++) {
        var match = lines[i].match(/^\s*([A-Za-z0-9_-]+)\s*=\s*["']?(#[0-9A-Fa-f]{6})["']?\s*(?:#.*)?$/)
        if (match) named[match[1]] = match[2]
      }
      view.themePalette = named
    }
  }

  function luminance(c) {
    function channel(v) { return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4) }
    return 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
  }
  function contrast(a, b) {
    var la = view.luminance(a)
    var lb = view.luminance(b)
    return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05)
  }
  function themeColor(names, fallback) {
    for (var i = 0; i < names.length; i++) {
      var value = view.themePalette[names[i]]
      if (!value) continue
      var color = Qt.color(value)
      if (view.contrast(color, view.background) >= 3) return color
    }
    return fallback
  }

  readonly property var tokenColors: ({
    keyword: view.themeColor(["magenta", "bright_magenta", "color5"], Commons.Color.accent),
    string: view.themeColor(["green", "bright_green", "color2"], Commons.Color.flatColor("green", "#6fba7a")),
    comment: Qt.alpha(view.foreground, 0.5),
    number: view.themeColor(["yellow", "bright_yellow", "color3"], Commons.Color.warning),
    constant: view.themeColor(["yellow", "bright_yellow", "color3"], Commons.Color.warning),
    function: view.themeColor(["blue", "bright_blue", "color4"], Commons.Color.accent),
    type: view.themeColor(["cyan", "bright_cyan", "color6"], Commons.Color.accent),
    key: view.themeColor(["blue", "bright_blue", "color4"], Commons.Color.accent),
    operator: Qt.alpha(view.foreground, 0.8),
    punctuation: Qt.alpha(view.foreground, 0.62),
    heading: Commons.Color.accent,
    link: Commons.Color.accent,
    emphasis: view.foreground,
    strong: view.foreground,
    code: view.themeColor(["cyan", "bright_cyan", "color6"], Commons.Color.accent)
  })

  function hex(color) {
    function part(v) { var s = Math.round(v * 255).toString(16); return s.length < 2 ? "0" + s : s }
    return "#" + part(color.r) + part(color.g) + part(color.b)
  }
  function escaped(text) {
    return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/\t/g, "    ").replace(/ /g, "&nbsp;")
  }

  // One line as StyledText: a colour per token class, masked secrets as a
  // link that reveals them.
  function styledLine(segments) {
    if (!segments || segments.length === 0) return "&nbsp;"
    var html = ""
    for (var i = 0; i < segments.length; i++) {
      var segment = segments[i]
      var text = view.escaped(segment.text || "")
      if (text === "") continue
      if (segment.secret === true) {
        html += view.reader.reveal ? "<font color=\"" + view.hex(Commons.Color.warning) + "\">" + text + "</font>"
          : "<a href=\"loadglass:reveal\">" + text + "</a>"
        continue
      }
      var cls = String(segment["class"] || "")
      var color = view.tokenColors[cls]
      if (color) {
        text = "<font color=\"" + view.hex(color) + "\">" + text + "</font>"
        if (cls === "comment" || cls === "emphasis") text = "<i>" + text + "</i>"
        if (cls === "strong" || cls === "heading") text = "<b>" + text + "</b>"
      }
      html += text
    }
    return html === "" ? "&nbsp;" : html
  }

  // ---- What went wrong, in words with a way out. { title, hint, actions }

  readonly property var failure: {
    var error = view.reader.fileError
    if (!error) return null
    var name = view.baseName(error.path || view.reader.path)
    var s = view.strings
    var back = view.reader.path !== "SKILL.md" ? [{ id: "back", label: s.t("reader.backToSkill") }] : []
    switch (error.code) {
    case "invalid-skill":
      return { title: s.t("reader.invalidTitle"), hint: s.t("reader.invalidHint"),
        detail: error.message, actions: [{ id: "folder", label: s.t("reader.openFolder") }] }
    case "outside-folder":
      return { title: s.t("reader.outsideTitle").arg(name), hint: error.message, detail: "", actions: back }
    case "not-found":
      return { title: s.t("reader.notFoundTitle").arg(name), hint: s.t("reader.notFoundHint"), detail: "",
        actions: [{ id: "rescan", label: s.t("header.rescan") }].concat(back) }
    case "permission-denied":
      return { title: s.t("reader.deniedTitle"), hint: error.message, detail: "",
        actions: [{ id: "retry", label: s.t("reader.retry") }, { id: "folder", label: s.t("reader.openFolder") }] }
    case "ambiguous":
      return { title: s.t("reader.ambiguousTitle").arg(view.reader.skillName), hint: s.t("reader.ambiguousHint"),
        detail: "", actions: (error.choices || []).map(function(client) {
          return { id: "from:" + client, label: s.t("reader.copyIn").arg(view.modelRoot.clientLabel(client)) }
        }) }
    case "timeout":
      return { title: s.t("reader.failedTitle").arg(name), hint: s.t("reader.timeout"), detail: "",
        actions: [{ id: "retry", label: s.t("reader.retry") }] }
    case "parse":
      return { title: s.t("reader.failedTitle").arg(name), hint: s.t("reader.parseError"), detail: "",
        actions: [{ id: "retry", label: s.t("reader.retry") }] }
    case "exit":
      return { title: s.t("reader.failedTitle").arg(name), hint: s.t("reader.exitCode").arg(error.detail), detail: "",
        actions: [{ id: "retry", label: s.t("reader.retry") }] }
    default:
      return { title: s.t("reader.failedTitle").arg(name), hint: error.message, detail: "",
        actions: [{ id: "retry", label: s.t("reader.retry") }, { id: "folder", label: s.t("reader.openFolder") }].concat(back) }
    }
  }

  function runAction(id) {
    if (id === "retry") view.reader.retry()
    else if (id === "back") view.openFile("SKILL.md")
    else if (id === "folder") view.modelRoot.openPath(view.absolutePath(""))
    else if (id === "file") view.modelRoot.openPath(view.absolutePath(view.reader.path))
    else if (id === "rescan") view.modelRoot.refresh()
    else if (id.indexOf("from:") === 0) view.reader.useCopy(id.slice(5))
    if (view.keyCatcher) view.keyCatcher.forceActiveFocus()
  }

  // ---- Pieces.

  // A quiet button: a glyph or a word, centred, with a tooltip.
  component IconButton: Rectangle {
    id: button
    property string glyph: ""
    property string tooltip: ""
    property bool on: false
    signal clicked()
    implicitWidth: Style.space(28)
    implicitHeight: Style.space(28)
    radius: Style.cornerRadius
    color: button.on ? Qt.alpha(Commons.Color.accent, 0.16)
      : buttonMouse.containsMouse ? Qt.alpha(view.foreground, 0.08) : "transparent"
    GlyphIcon {
      anchors.centerIn: parent
      glyph: button.glyph
      size: Style.space(13)
      color: button.on ? Commons.Color.accent : view.foreground
      opacity: button.on || buttonMouse.containsMouse ? 1 : 0.7
      fontFamily: view.fontFamily
    }
    MouseArea {
      id: buttonMouse
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onClicked: button.clicked()
    }
    PanelToolTip { visible: buttonMouse.containsMouse && button.tooltip !== ""; text: button.tooltip }
    Accessible.role: Accessible.Button
    Accessible.name: button.tooltip
  }

  // The file tree: normal text, the open file in the selection pill.
  component FileTree: ListView {
    id: tree
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    model: view.reader.entries
    spacing: Style.space(1)
    ScrollBar.vertical: ScrollBar { policy: tree.contentHeight > tree.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }

    delegate: Rectangle {
      id: node
      required property var modelData
      readonly property string entryKind: String(modelData.kind || "")
      readonly property bool opens: entryKind === "file" || entryKind === "link"
      readonly property bool current: opens && modelData.path === view.reader.path
      readonly property bool outside: entryKind === "link" && modelData.inside !== true
      width: tree.width - (tree.ScrollBar.vertical.visible ? Style.space(8) : 0)
      height: Style.space(26)
      radius: Style.cornerRadius
      color: node.current ? Qt.alpha(Commons.Color.accent, 0.16)
        : nodeMouse.containsMouse && node.opens ? Qt.alpha(view.foreground, 0.07) : "transparent"

      GlyphIcon {
        id: nodeIcon
        x: Style.space(6) + node.modelData.depth * Style.space(12)
        anchors.verticalCenter: parent.verticalCenter
        size: Style.space(12)
        // md-folder, md-link, md-language-markdown, md-file
        glyph: node.entryKind === "folder" || node.entryKind === "collapsed" ? "\u{F024B}"
          : node.entryKind === "link" ? "\u{F0337}"
          : /\.(md|markdown)$/i.test(node.modelData.name) ? "\u{F0354}" : "\u{F0214}"
        color: view.foreground
        opacity: node.current ? 1 : 0.55
        fontFamily: view.fontFamily
      }
      Text {
        anchors.left: nodeIcon.right
        anchors.leftMargin: Style.space(6)
        anchors.right: nodeSize.left
        anchors.rightMargin: Style.space(6)
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: node.modelData.name + (node.entryKind === "folder" ? "/" : "")
        color: view.foreground
        opacity: node.outside ? 0.5 : 1
        font.family: view.fontFamily
        font.pixelSize: Style.font.caption
        font.bold: node.current
        elide: Text.ElideMiddle
      }
      Text {
        id: nodeSize
        anchors.right: parent.right
        anchors.rightMargin: Style.space(6)
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: node.entryKind === "file" ? view.formatSize(node.modelData.size)
          : node.entryKind === "collapsed" ? view.strings.tn("reader.collapsed", node.modelData.count || 0)
            .arg(Commons.I18n.formatNumber(node.modelData.count || 0))
          : node.outside ? "↗" : ""
        color: view.mutedColor
        font.family: view.fontFamily
        font.pixelSize: Style.font.caption
      }
      MouseArea {
        id: nodeMouse
        anchors.fill: parent
        hoverEnabled: true
        enabled: node.opens
        cursorShape: node.opens ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: view.openFile(String(node.modelData.path))
      }
      PanelToolTip {
        visible: nodeMouse.containsMouse && (node.outside || node.modelData.depthLimited === true || !!node.modelData.error)
        text: node.outside ? view.strings.t("reader.linkOutside").arg(String(node.modelData.target || ""))
          : node.modelData.error ? String(node.modelData.error) : view.strings.t("reader.depthLimited")
      }
      Accessible.role: Accessible.ListItem
      Accessible.name: node.modelData.path
      Accessible.selected: node.current
    }

    footer: Text {
      width: tree.width
      visible: view.reader.treeTruncated
      topPadding: Style.space(6)
      textFormat: Text.PlainText
      text: view.strings.t("reader.treeTruncated")
      color: view.mutedColor
      font.family: view.fontFamily
      font.pixelSize: Style.font.caption
      wrapMode: Text.WordWrap
    }
  }

  // A warning line above the text.
  component Note: Rectangle {
    id: note
    property string text: ""
    width: parent ? parent.width : 0
    height: noteText.implicitHeight + Style.space(12)
    radius: Style.cornerRadius
    color: Qt.alpha(Commons.Color.warning, 0.08)
    border.width: 1
    border.color: Qt.alpha(Commons.Color.warning, 0.4)
    Text {
      id: noteText
      x: Style.space(10)
      anchors.verticalCenter: parent.verticalCenter
      width: parent.width - Style.space(20)
      textFormat: Text.PlainText
      text: note.text
      color: view.foreground
      font.family: view.fontFamily
      font.pixelSize: Style.font.caption
      wrapMode: Text.WordWrap
    }
  }

  // Spinner and words, for the tree and the file.
  component Loading: Row {
    id: loading
    property string text: ""
    spacing: Style.space(8)
    Spinner { anchors.verticalCenter: parent.verticalCenter; color: Commons.Color.accent }
    Text {
      anchors.verticalCenter: parent.verticalCenter
      textFormat: Text.PlainText
      text: loading.text
      color: view.foreground
      opacity: 0.75
      font.family: view.fontFamily
      font.pixelSize: Style.font.caption
    }
  }

  // ---- Header: ☰ or the file picker, where we are, ✕.

  Item {
    id: header
    width: parent.width
    height: Style.space(36)

    IconButton {
      id: railButton
      visible: view.railFits
      anchors.left: parent.left
      anchors.verticalCenter: parent.verticalCenter
      glyph: "\u{F035C}" // md-menu
      on: view.treeShown
      tooltip: view.strings.t("reader.toggleFiles")
      onClicked: view.treeShown = !view.treeShown
    }

    // Narrow: the file name is the picker.
    Rectangle {
      id: pickerButton
      visible: !view.railFits
      anchors.left: parent.left
      anchors.verticalCenter: parent.verticalCenter
      // The label's room comes from the header, never from this button's
      // own width (that would be a layout loop).
      readonly property real labelRoom: Math.max(Style.space(40), header.width * 0.6 - Style.space(32))
      width: pickerRow.implicitWidth + Style.space(16)
      height: Style.space(28)
      radius: Style.cornerRadius
      color: view.pickerOpen ? Qt.alpha(Commons.Color.accent, 0.16)
        : pickerMouse.containsMouse ? Qt.alpha(view.foreground, 0.08) : "transparent"
      border.width: 1
      border.color: view.pickerOpen ? Commons.Color.accent : Qt.alpha(view.foreground, 0.2)
      Row {
        id: pickerRow
        anchors.centerIn: parent
        spacing: Style.space(6)
        Text {
          anchors.verticalCenter: parent.verticalCenter
          width: Math.min(implicitWidth, pickerButton.labelRoom)
          textFormat: Text.PlainText
          text: view.baseName(view.reader.path)
          color: view.foreground
          font.family: view.fontFamily
          font.pixelSize: Style.font.caption
          font.bold: true
          elide: Text.ElideMiddle
        }
        GlyphIcon {
          anchors.verticalCenter: parent.verticalCenter
          glyph: "\u{F0140}" // md-chevron-down
          size: Style.space(10)
          color: view.foreground
          fontFamily: view.fontFamily
        }
      }
      MouseArea {
        id: pickerMouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: view.pickerOpen = !view.pickerOpen
      }
      PanelToolTip { visible: pickerMouse.containsMouse; text: view.strings.t("reader.files") }
      Accessible.role: Accessible.ButtonDropDown
      Accessible.name: view.strings.t("reader.files")
    }

    // skill / folder / file
    Text {
      id: crumb
      anchors.left: view.railFits ? railButton.right : pickerButton.right
      anchors.leftMargin: Style.space(8)
      anchors.right: closeButton.left
      anchors.rightMargin: Style.space(8)
      anchors.verticalCenter: parent.verticalCenter
      textFormat: Text.StyledText
      text: {
        var parts = view.reader.path.split("/")
        var last = parts.pop()
        var lead = [view.reader.skillName].concat(parts).map(view.escaped).join("&nbsp;/&nbsp;")
        return view.railFits
          ? "<font color=\"" + view.hex(view.mutedColor) + "\">" + lead + "&nbsp;/&nbsp;</font><b>" + view.escaped(last) + "</b>"
          : "<font color=\"" + view.hex(view.mutedColor) + "\">" + lead + "</font>"
      }
      color: view.foreground
      font.family: view.fontFamily
      font.pixelSize: Style.font.bodySmall
      elide: Text.ElideLeft
    }

    IconButton {
      id: closeButton
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      glyph: "\u{F0156}" // md-close
      tooltip: view.strings.t("reader.close")
      onClicked: view.modelRoot.closeReader()
    }
  }

  Rectangle {
    id: headerRule
    anchors.top: header.bottom
    anchors.topMargin: Style.space(6)
    width: parent.width
    height: 1
    color: view.lineColor
  }

  // ---- Body: rail and content.

  Item {
    id: body
    anchors.top: headerRule.bottom
    anchors.topMargin: Style.space(8)
    anchors.left: parent.left
    anchors.right: parent.right
    anchors.bottom: parent.bottom

    Item {
      id: rail
      visible: view.railVisible
      width: visible ? Math.min(Style.space(200), Math.round(body.width * 0.34)) : 0
      height: body.height

      FileTree {
        anchors.fill: parent
        anchors.rightMargin: Style.space(8)
        visible: view.reader.treeState === "ready"
      }
      Loading {
        visible: view.reader.treeState === "loading"
        x: Style.space(6)
        y: Style.space(6)
        text: view.strings.t("reader.loadingFiles")
      }
      Column {
        visible: view.reader.treeState === "error"
        x: Style.space(6)
        y: Style.space(6)
        width: rail.width - Style.space(16)
        spacing: Style.space(6)
        Text {
          width: parent.width
          textFormat: Text.PlainText
          text: view.strings.t("reader.filesFailed")
          color: Commons.Color.urgent
          font.family: view.fontFamily
          font.pixelSize: Style.font.caption
          wrapMode: Text.WordWrap
        }
        Text {
          width: parent.width
          visible: text !== ""
          textFormat: Text.PlainText
          text: view.reader.treeError ? String(view.reader.treeError.message || "") : ""
          color: view.mutedColor
          font.family: view.fontFamily
          font.pixelSize: Style.font.caption
          wrapMode: Text.WordWrap
        }
        Button {
          text: view.strings.t("reader.retry")
          bordered: true
          foreground: view.foreground
          fontFamily: view.fontFamily
          fontSize: Style.font.caption
          onClicked: view.reader.loadTree()
        }
      }

      Rectangle {
        anchors.right: parent.right
        width: 1
        height: parent.height
        color: view.lineColor
      }
    }

    Item {
      id: content
      x: rail.width + (rail.visible ? Style.space(14) : 0)
      width: body.width - x
      height: body.height

      // Size, type, Source, secrets: one quiet line above the text.
      Item {
        id: meta
        visible: view.reader.fileState === "ready" && !!view.file
        width: parent.width
        height: visible ? Math.max(metaText.implicitHeight, Style.space(26)) : 0

        Text {
          id: metaText
          anchors.left: parent.left
          anchors.right: metaButtons.left
          anchors.rightMargin: Style.space(8)
          anchors.verticalCenter: parent.verticalCenter
          textFormat: Text.PlainText
          text: {
            if (!view.file) return ""
            var parts = [view.formatSize(view.file.size)]
            var kinds = { markdown: "reader.kind.markdown", text: "reader.kind.text", image: "reader.kind.image",
              binary: "reader.kind.binary", too_large: "reader.kind.binary" }
            if (view.kind === "code") parts.push(String(view.file.language || ""))
            else if (kinds[view.kind]) parts.push(view.strings.t(kinds[view.kind]))
            if (view.kind === "image" && view.file.width > 0)
              parts.push(view.strings.t("reader.imageSize").arg(Commons.I18n.formatNumber(view.file.width))
                .arg(Commons.I18n.formatNumber(view.file.height)))
            return parts.filter(function(part) { return part !== "" }).join(" · ")
          }
          color: view.mutedColor
          font.family: view.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
        }

        Row {
          id: metaButtons
          anchors.right: parent.right
          anchors.verticalCenter: parent.verticalCenter
          spacing: Style.space(6)

          // Secrets: masked until asked; the CLI reads the file again.
          Button {
            anchors.verticalCenter: parent.verticalCenter
            visible: !!view.file && (view.file.secretCount || 0) > 0
            text: view.reader.reveal
              ? view.strings.tn("reader.secretsShown", view.file ? view.file.secretCount || 0 : 0)
                .arg(Commons.I18n.formatNumber(view.file ? view.file.secretCount || 0 : 0)) + " · " + view.strings.t("reader.hide")
              : view.strings.tn("reader.secretsMasked", view.file ? view.file.secretCount || 0 : 0)
                .arg(Commons.I18n.formatNumber(view.file ? view.file.secretCount || 0 : 0)) + " · " + view.strings.t("reader.reveal")
            bordered: true
            foreground: Commons.Color.warning
            fontFamily: view.fontFamily
            fontSize: Style.font.caption
            tooltipText: view.reader.reveal ? "" : view.strings.t("reader.revealTooltip")
            onClicked: view.reader.read(view.reader.path, !view.reader.reveal)
          }
          Button {
            anchors.verticalCenter: parent.verticalCenter
            visible: view.kind === "markdown"
            text: view.sourceMode ? view.strings.t("reader.rendered") : view.strings.t("reader.source")
            selected: view.sourceMode
            bordered: true
            foreground: view.foreground
            fontFamily: view.fontFamily
            fontSize: Style.font.caption
            tooltipText: (view.sourceMode ? view.strings.t("reader.renderedTooltip") : view.strings.t("reader.sourceTooltip")) + " (m)"
            onClicked: view.toggleSource()
          }
        }
      }

      // Truncated text, frontmatter problems: said once, above the text.
      Column {
        id: notes
        anchors.top: meta.bottom
        anchors.topMargin: visible ? Style.space(6) : 0
        width: parent.width
        spacing: Style.space(6)
        visible: view.reader.fileState === "ready" && (truncatedNote.visible || problemNote.visible || longNote.visible)

        Note {
          id: truncatedNote
          visible: !!view.file && view.file.truncated === true
          text: view.file ? view.strings.t("reader.truncated").arg(view.formatSize(512 * 1024)).arg(view.formatSize(view.file.size)) : ""
        }
        Note {
          id: problemNote
          visible: view.kind === "markdown" && !!view.file.frontmatter && !!view.file.frontmatter.problem
          text: visible ? String(view.file.frontmatter.problem) : ""
        }
        Note {
          id: longNote
          visible: view.kind === "markdown" && !view.sourceMode && view.markdownBody.length > view.renderLimit
          text: view.strings.t("reader.tooLongToRender")
        }
      }

      Item {
        id: viewport
        anchors.top: notes.visible ? notes.bottom : meta.bottom
        anchors.topMargin: Style.space(8)
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom

        // Reading: motion and the file's name, never a blank pane.
        Column {
          anchors.centerIn: parent
          visible: view.reader.fileState === "loading"
          spacing: Style.space(4)
          Loading {
            anchors.horizontalCenter: parent.horizontalCenter
            text: view.strings.t("reader.reading").arg(view.reader.path)
          }
          Text {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: view.sizeOf(view.reader.path) >= 0
            textFormat: Text.PlainText
            text: view.formatSize(view.sizeOf(view.reader.path))
            color: view.mutedColor
            font.family: view.fontFamily
            font.pixelSize: Style.font.caption
          }
        }

        // An error: what happened, why, and what to do.
        Column {
          id: errorCard
          visible: view.reader.fileState === "error" && !!view.failure
          anchors.centerIn: parent
          width: Math.min(parent.width - Style.space(24), Style.space(420))
          spacing: Style.space(8)

          Text {
            anchors.horizontalCenter: parent.horizontalCenter
            textFormat: Text.PlainText
            text: "!"
            color: Commons.Color.urgent
            font.family: view.fontFamily
            font.pixelSize: Style.font.display
          }
          Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            textFormat: Text.PlainText
            text: view.failure ? view.failure.title : ""
            color: view.foreground
            font.family: view.fontFamily
            font.pixelSize: Style.font.body
            font.bold: true
            wrapMode: Text.WordWrap
          }
          Text {
            width: parent.width
            visible: text !== ""
            horizontalAlignment: Text.AlignHCenter
            textFormat: Text.PlainText
            text: view.failure ? view.failure.hint : ""
            color: view.foreground
            opacity: 0.7
            font.family: view.fontFamily
            font.pixelSize: Style.font.caption
            wrapMode: Text.WordWrap
            lineHeight: 1.25
          }
          Text {
            width: parent.width
            visible: text !== ""
            horizontalAlignment: Text.AlignHCenter
            textFormat: Text.PlainText
            text: view.failure ? view.failure.detail : ""
            color: view.mutedColor
            font.family: view.fontFamily
            font.pixelSize: Style.font.caption
            wrapMode: Text.WordWrap
          }
          // A Flow measured by its own width collapses to one button per
          // line; the buttons are few and short, so a centred Row fits.
          Row {
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: Style.space(8)
            topPadding: Style.space(4)
            Repeater {
              model: view.failure ? view.failure.actions : []
              delegate: Button {
                required property var modelData
                text: modelData.label
                bordered: true
                foreground: view.foreground
                fontFamily: view.fontFamily
                fontSize: Style.font.caption
                onClicked: view.runAction(modelData.id)
              }
            }
          }
        }

        // Rendered Markdown, under its frontmatter card.
        Flickable {
          id: markdownFlick
          anchors.fill: parent
          visible: view.reader.fileState === "ready" && view.renderMarkdown
          clip: true
          contentWidth: width
          contentHeight: markdownColumn.implicitHeight + Style.space(16)
          boundsBehavior: Flickable.StopAtBounds
          ScrollBar.vertical: ScrollBar { policy: markdownFlick.contentHeight > markdownFlick.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }

          Column {
            id: markdownColumn
            width: markdownFlick.width - Style.space(14)
            spacing: Style.space(12)

            // name, description, version: a small key/value card.
            Rectangle {
              id: frontmatterCard
              readonly property var fields: view.kind === "markdown" && view.file.frontmatter && view.file.frontmatter.fields
                ? view.file.frontmatter.fields : null
              readonly property var keys: fields ? ["name", "description", "version"].filter(function(key) {
                return fields[key] !== undefined && String(fields[key]) !== "" }) : []
              visible: keys.length > 0
              width: parent.width
              height: visible ? fieldsColumn.implicitHeight + Style.space(16) : 0
              radius: Style.cornerRadius
              color: Qt.alpha(view.foreground, 0.04)
              border.width: 1
              border.color: view.lineColor

              Column {
                id: fieldsColumn
                x: Style.space(10)
                y: Style.space(8)
                width: parent.width - Style.space(20)
                spacing: Style.space(4)
                Repeater {
                  model: frontmatterCard.keys
                  delegate: Item {
                    required property var modelData
                    width: fieldsColumn.width
                    height: Math.max(fieldKey.implicitHeight, fieldValue.implicitHeight)
                    Text {
                      id: fieldKey
                      width: Style.space(86)
                      textFormat: Text.PlainText
                      text: String(modelData)
                      color: view.mutedColor
                      font.family: view.fontFamily
                      font.pixelSize: Style.font.caption
                    }
                    Text {
                      id: fieldValue
                      x: fieldKey.width + Style.space(8)
                      width: parent.width - x
                      textFormat: Text.PlainText
                      text: String(frontmatterCard.fields[modelData])
                      color: view.foreground
                      font.family: view.fontFamily
                      font.pixelSize: Style.font.caption
                      wrapMode: Text.WordWrap
                    }
                  }
                }
              }
            }

            Text {
              id: markdownText
              width: parent.width
              textFormat: Text.MarkdownText
              text: view.renderMarkdown ? view.markdownBody : ""
              color: view.foreground
              linkColor: Commons.Color.accent
              font.family: view.fontFamily
              font.pixelSize: Style.font.bodySmall
              wrapMode: Text.WordWrap
              lineHeight: 1.2
              onLinkActivated: function(link) { view.followLink(link) }
              HoverHandler { cursorShape: markdownText.hoveredLink !== "" ? Qt.PointingHandCursor : Qt.ArrowCursor }
            }
          }
        }

        // Code, plain text and Markdown source: numbered, coloured lines.
        ListView {
          id: linesView
          anchors.fill: parent
          visible: view.reader.fileState === "ready" && !!view.file && !!view.file.lines && !view.renderMarkdown
          clip: true
          boundsBehavior: Flickable.StopAtBounds
          model: visible ? view.file.lines : []
          readonly property int gutter: Math.max(2, String(count).length) * Style.space(8) + Style.space(4)
          ScrollBar.vertical: ScrollBar { policy: linesView.contentHeight > linesView.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }

          delegate: Item {
            id: lineItem
            required property var modelData
            required property int index
            width: linesView.width - Style.space(10)
            height: lineBody.implicitHeight

            Text {
              width: linesView.gutter
              horizontalAlignment: Text.AlignRight
              textFormat: Text.PlainText
              text: String(lineItem.index + 1)
              color: view.foreground
              opacity: 0.35
              font.family: "monospace"
              font.pixelSize: Style.font.caption
            }
            Text {
              id: lineBody
              x: linesView.gutter + Style.space(12)
              width: lineItem.width - x
              textFormat: Text.StyledText
              text: view.styledLine(lineItem.modelData)
              color: view.foreground
              linkColor: Commons.Color.warning
              font.family: "monospace"
              font.pixelSize: Style.font.caption
              wrapMode: Text.WrapAnywhere
              onLinkActivated: function(link) {
                if (link === "loadglass:reveal") view.reader.read(view.reader.path, true)
              }
              HoverHandler { cursorShape: lineBody.hoveredLink !== "" ? Qt.PointingHandCursor : Qt.ArrowCursor }
              PanelToolTip {
                visible: lineBody.hoveredLink === "loadglass:reveal"
                text: view.strings.t("reader.revealTooltip")
              }
            }
          }
        }

        // An image, fitted, on a quiet frame.
        Rectangle {
          anchors.top: parent.top
          anchors.horizontalCenter: parent.horizontalCenter
          visible: view.reader.fileState === "ready" && view.kind === "image"
          width: Math.min(parent.width, image.paintedWidth + Style.space(2))
          height: Math.min(parent.height, image.paintedHeight + Style.space(2))
          color: "transparent"
          border.width: 1
          border.color: view.lineColor
          radius: Style.cornerRadius

          Image {
            id: image
            anchors.centerIn: parent
            width: Math.min(viewport.width - Style.space(2), view.file && view.file.width > 0 ? view.file.width : viewport.width)
            height: Math.min(viewport.height - Style.space(2), view.file && view.file.height > 0 ? view.file.height : viewport.height)
            fillMode: Image.PreserveAspectFit
            asynchronous: true
            cache: false
            source: view.kind === "image" && view.file.file ? Util.fileUrl(String(view.file.file)) : ""
            sourceSize.width: Math.min(2048, Math.max(1, Math.round(viewport.width * 2)))
          }
          Loading {
            anchors.centerIn: parent
            visible: image.status === Image.Loading
            text: view.strings.t("reader.reading").arg(view.reader.path)
          }
          Text {
            anchors.centerIn: parent
            visible: image.status === Image.Error
            textFormat: Text.PlainText
            text: view.strings.t("reader.imageFailed")
            color: Commons.Color.urgent
            font.family: view.fontFamily
            font.pixelSize: Style.font.caption
          }
        }

        // Binary and very large files: a card with what it is and a way to
        // open it elsewhere.
        Column {
          visible: view.reader.fileState === "ready" && (view.kind === "binary" || view.kind === "too_large")
          anchors.centerIn: parent
          width: Math.min(parent.width - Style.space(24), Style.space(380))
          spacing: Style.space(6)

          GlyphIcon {
            anchors.horizontalCenter: parent.horizontalCenter
            glyph: "\u{F0214}"
            size: Style.space(28)
            color: view.foreground
            opacity: 0.45
            fontFamily: view.fontFamily
          }
          Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            textFormat: Text.PlainText
            text: view.kind === "too_large" ? view.strings.t("reader.tooLargeTitle").arg(view.baseName(view.reader.path))
              : view.strings.t("reader.binaryTitle").arg(view.baseName(view.reader.path))
            color: view.foreground
            font.family: view.fontFamily
            font.pixelSize: Style.font.body
            font.bold: true
            wrapMode: Text.WordWrap
          }
          Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            textFormat: Text.PlainText
            text: view.file ? [String(view.file.mime || ""), view.formatSize(view.file.size),
              view.kind === "too_large" ? view.strings.t("reader.tooLargeHint").arg(view.formatSize(view.file.limit || 20971520)) : ""]
              .filter(function(part) { return part !== "" }).join(" · ") : ""
            color: view.mutedColor
            font.family: view.fontFamily
            font.pixelSize: Style.font.caption
            wrapMode: Text.WordWrap
          }
          Row {
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: Style.space(8)
            topPadding: Style.space(6)
            Button {
              text: view.strings.t("reader.openFile")
              bordered: true
              foreground: view.foreground
              fontFamily: view.fontFamily
              fontSize: Style.font.caption
              onClicked: view.runAction("file")
            }
            Button {
              text: view.strings.t("reader.openFolder")
              bordered: true
              foreground: view.foreground
              fontFamily: view.fontFamily
              fontSize: Style.font.caption
              onClicked: view.runAction("folder")
            }
          }
        }
      }
    }

    // Narrow: the tree drops down over the text.
    Rectangle {
      id: picker
      z: 10
      visible: !view.railFits && view.pickerOpen
      x: 0
      y: 0
      width: Math.min(body.width, Style.space(360))
      height: Math.min(body.height, pickerTree.contentHeight + Style.space(16) + (pickerLoading.visible ? Style.space(30) : 0))
      radius: Style.cornerRadius
      color: Qt.rgba(view.background.r, view.background.g, view.background.b, 1)
      border.width: 1
      border.color: Qt.alpha(view.foreground, 0.25)

      FileTree {
        id: pickerTree
        anchors.fill: parent
        anchors.margins: Style.space(8)
        visible: view.reader.treeState === "ready"
      }
      Loading {
        id: pickerLoading
        visible: view.reader.treeState === "loading"
        x: Style.space(10)
        y: Style.space(10)
        text: view.strings.t("reader.loadingFiles")
      }
    }
  }
}
