//! Rendering tests. Screens are drawn into a `TestBackend` at 160x45 and
//! 80x24 and compared with the text snapshots in `snapshots/`. Run with
//! `UPDATE_SNAPSHOTS=1` to rewrite them after an intended change, then
//! review the diff.

use super::*;
use crate::args::Launch;
use crate::fixture;
use crate::model::Facet;
use crate::runner::ScanResult;
use crate::theme::ThemeColors;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::Color;

const WIDE: (u16, u16) = (160, 45);
const NARROW: (u16, u16) = (80, 24);

fn app_with(launch: Launch) -> App {
    let mut app = App::with_launch("definitely-not-installed-skills-cli".into(), None, launch);
    app.home = fixture::HOME.into();
    app.apply_test_result(ScanResult {
        snapshot: Some(fixture::snapshot("complete")),
        warning: None,
        error: None,
    });
    app
}

fn loaded() -> App {
    app_with(Launch {
        owner: Owner::All,
        ..Launch::default()
    })
}

fn render(app: &App, (width, height): (u16, u16)) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| draw(frame, app))
        .expect("draw succeeds");
    terminal.backend().buffer().clone()
}

fn screen(buffer: &Buffer) -> String {
    let area = buffer.area;
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn assert_snapshot(name: &str, buffer: &Buffer) {
    let actual = screen(buffer) + "\n";
    let path = format!("{}/snapshots/{name}.txt", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(format!("{}/snapshots", env!("CARGO_MANIFEST_DIR")))
            .expect("snapshot dir");
        std::fs::write(&path, &actual).expect("write snapshot");
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing {path}; run with UPDATE_SNAPSHOTS=1"));
    assert_eq!(
        expected, actual,
        "{name} changed; rerun with UPDATE_SNAPSHOTS=1 if intended"
    );
}

fn text_of(lines: &[Line<'_>]) -> String {
    lines.iter().map(plain).collect::<Vec<_>>().join("\n")
}

#[test]
fn list_and_detail_at_both_sizes() {
    let app = loaded();
    let wide = render(&app, WIDE);
    assert_snapshot("list_160x45", &wide);
    let text = screen(&wide);
    assert!(text.contains("Scanned 00:00 UTC"), "{text}");
    assert!(
        !text.contains("shown") && !text.contains("tokens always loaded"),
        "the footer keeps only the scan time: {text}"
    );
    assert!(text.contains("Skills 2"), "kind tab counts");
    assert!(text.contains("Yours 1"), "owner tab counts");
    assert!(!text.contains('▔'), "no underline under the selected tab");
    assert!(
        !text.contains("EVERYTHING"),
        "group headers already name the owner groups"
    );
    assert!(text.contains("INSTALLED BY YOU"));
    assert!(text.contains("Linked from"));

    let narrow = render(&app, NARROW);
    assert_snapshot("list_80x24", &narrow);
    assert!(
        !screen(&narrow).contains("Linked from"),
        "the inspector collapses on narrow terminals"
    );
}

#[test]
fn one_line_per_record_with_badges_and_marks() {
    let app = loaded();
    let text = screen(&render(&app, WIDE));
    let deploy = text
        .lines()
        .find(|line| line.contains("● deploy"))
        .expect("deploy row");
    assert!(
        deploy.contains("deploy") && deploy.ends_with("CL CX  │"),
        "{deploy}"
    );
    assert!(
        !deploy.contains("×2"),
        "identical links are not news: {deploy}"
    );
    let imagegen = text
        .lines()
        .find(|line| line.contains("● imagegen"))
        .expect("imagegen row");
    assert!(imagegen.contains("2 copies ≠"), "{imagegen}");
    assert!(
        imagegen.contains("imagegen  ~/.codex/skills"),
        "drifted copies lead with their folder: {imagegen}"
    );
    assert!(!text.contains("[CU]"), "no bracketed client marks");
}

fn row_of(buffer: &Buffer, needle: &str) -> u16 {
    (0..buffer.area.height)
        .find(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, *y)].symbol())
                .collect::<String>()
                .contains(needle)
        })
        .unwrap_or_else(|| panic!("no row with {needle}"))
}

const THEME: &str = r##"
accent = "#7d82d9"
selection = "#252e56"
muted = "#6d7db6"
background = "#060B1E"
dark_background = "#040816"
lighter_background = "#131a3a"
foreground = "#ffcead"
orange = "#eb8b54"
"##;

fn themed() -> Palette {
    Palette::themed(&ThemeColors::parse(THEME).expect("theme"))
}

#[test]
fn selected_row_is_an_accent_marked_bar_in_ansi() {
    let app = loaded();
    let buffer = render(&app, WIDE);
    let y = row_of(&buffer, "● deploy");
    let bar = MARGIN;
    assert_eq!(
        buffer[(bar, y)].symbol(),
        "▎",
        "accent marker on the left edge"
    );
    assert_eq!(buffer[(bar, y)].fg, Color::Cyan);
    assert_eq!(buffer[(bar, y + 1)].symbol(), "▎", "and on the description");
    for x in 3..80 {
        assert!(
            !buffer[(x, y)].modifier.contains(Modifier::REVERSED),
            "no reversed block"
        );
    }
    let other = row_of(&buffer, "● imagegen");
    assert_eq!(buffer[(bar, other)].symbol(), " ");
}

#[test]
fn omarchy_theme_fills_panes_and_paints_a_selection_bar() {
    let mut app = loaded();
    app.palette = themed();
    let buffer = render(&app, WIDE);
    let y = row_of(&buffer, "● deploy");
    let selection = Color::Rgb(0x25, 0x2e, 0x56);
    let background = Color::Rgb(0x06, 0x0b, 0x1e);
    assert_eq!(buffer[(MARGIN, y)].symbol(), "▎");
    assert_eq!(buffer[(MARGIN, y)].fg, Color::Rgb(0x7d, 0x82, 0xd9));
    for row in [y, y + 1] {
        for x in MARGIN..60 {
            let cell = &buffer[(x, row)];
            assert_eq!(cell.bg, selection, "selection bar at x={x}, y={row}");
            assert!(!cell.modifier.contains(Modifier::REVERSED));
        }
    }
    let other = row_of(&buffer, "● imagegen");
    assert_eq!(buffer[(10, other)].bg, background);
    // One background everywhere, like the plugin: margins, header, inspector.
    for (x, y) in [(0, 0), (150, 0), (150, 40), (0, 44)] {
        assert_eq!(buffer[(x, y)].bg, background, "({x}, {y})");
    }
    // Rounded search field and buttons in a hairline colour.
    let text = screen(&buffer);
    assert!(text.lines().nth(1).is_some_and(|line| line.contains("╭")));
    assert!(
        text.contains("│ + Add │") && text.contains("│ Rescan │"),
        "{text}"
    );
    // The selected kind and owner tabs are one accent-tinted pill, with
    // no underline row; kinds and owners share one row.
    let tint = themed().tint_bg;
    let tabs = row_of(&buffer, "Skills 2");
    let at = (0..buffer.area.width)
        .find(|x| buffer[(*x, tabs)].symbol() == "S")
        .expect("Skills tab");
    for x in at - 1..at + 9 {
        assert_eq!(buffer[(x, tabs)].bg, tint, "Skills pill at x={x}");
    }
    assert_eq!(buffer[(at + 7, tabs)].fg, Color::Rgb(0x7d, 0x82, 0xd9));
    assert_ne!(buffer[(at + 12, tabs)].bg, tint, "MCP is not selected");
    assert_eq!(row_of(&buffer, "All 2"), tabs, "owner tabs on the same row");
    assert_ne!(buffer[(at, tabs + 1)].symbol(), "▔");
    // The "TO DISABLE"-style card and keycaps sit on lighter_background;
    // Claude's badge is orange.
    let deploy = (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect::<String>();
    let at = deploy.find("CL CX").expect("badges") as u16;
    let at = deploy[..at as usize].chars().count() as u16;
    assert_eq!(buffer[(at, y)].fg, Color::Rgb(0xeb, 0x8b, 0x54));
    let footer = 44;
    let key = (0..buffer.area.width)
        .find(|x| buffer[(*x, footer)].symbol() == "?")
        .expect("help keycap");
    assert_eq!(buffer[(key, footer)].bg, Color::Rgb(0x13, 0x1a, 0x3a));
}

#[test]
fn skills_cli_installs_show_manage_keys() {
    let snapshot = fixture::snapshot("complete");
    let rows = crate::model::rows_for_page(&snapshot, Page::Skills);
    let mut row = rows
        .iter()
        .find(|row| row.name == "deploy")
        .expect("deploy")
        .clone();
    let paths = PathContext::new(fixture::HOME, &[]);
    let before = text_of(&detail_lines(
        &row,
        &paths,
        None,
        &Related::default(),
        Palette::ansi(),
        80,
    ));
    assert!(before.contains(&field_text("Source", "You")), "{before}");
    if let Some(control) = row.control.as_mut() {
        control.installer = Some("skills".into());
    }
    let after = text_of(&detail_lines(
        &row,
        &paths,
        None,
        &Related::default(),
        Palette::ansi(),
        80,
    ));
    assert!(
        after.contains(&field_text(
            "Source",
            "You · skills CLI · acme/skills  ✓ matches source"
        )),
        "{after}"
    );
    assert!(
        !after.contains("Manage"),
        "actions live in the . menu: {after}"
    );
    let items = crate::menu::items(&row, &[("U", "unlink"), ("L", "link to client")], None);
    let ordered = items
        .iter()
        .filter_map(crate::menu::MenuItem::key)
        .collect::<String>();
    assert_eq!(ordered, "uLeyUD", "change, open, then danger");
    assert_eq!(
        crate::manage::request(&row, crate::manage::ManageAction::Update).map(|r| r.args),
        Some(vec![
            "skills".to_owned(),
            "update".to_owned(),
            "deploy".to_owned(),
            "--global".to_owned()
        ]),
        "global lockfile scope adds --global"
    );
    let help = HELP
        .iter()
        .flat_map(|(_, keys)| keys.iter())
        .any(|(key, _)| *key == "L u U T D S");
    assert!(help, "help lists the manage keys");
}

#[test]
fn narrow_inspector_toggles_with_enter() {
    let mut app = loaded();
    app.toggle_detail();
    let narrow = render(&app, NARROW);
    assert_snapshot("detail_80x24", &narrow);
    let text = screen(&narrow);
    assert!(text.contains("Esc back to the list"));
    assert!(text.contains("Updated         2026-12-01 · installed 2026-11-02"));
    assert!(text.contains("Location"));
    assert!(!text.contains("OWNERSHIP"), "no section headings");
}

#[test]
fn help_overlay_at_both_sizes() {
    let mut app = loaded();
    app.toggle_help();
    let wide = render(&app, WIDE);
    assert_snapshot("help_160x45", &wide);
    let narrow = render(&app, NARROW);
    assert_snapshot("help_80x24", &narrow);
    let text = screen(&narrow);
    assert!(text.contains("Keys · any key closes"));
    assert!(
        text.contains("ask first; MCP servers are never run"),
        "{text}"
    );
}

#[test]
fn empty_search_says_where_matches_are() {
    let app = app_with(Launch {
        page: Page::Mcps,
        owner: Owner::All,
        search: "deploy".into(),
        select: None,
    });
    let wide = render(&app, WIDE);
    assert_snapshot("empty_search_160x45", &wide);
    let narrow = render(&app, NARROW);
    assert_snapshot("empty_search_80x24", &narrow);
    let text = screen(&wide);
    assert!(text.contains("Nothing matches “deploy”."), "{text}");
    assert!(text.contains("Found elsewhere: 1 skill."), "{text}");
    assert!(
        text.contains("Press ←→ to switch kind or o to switch owner group."),
        "{text}"
    );
}

#[test]
fn scanning_state_shows_motion_and_the_step() {
    let mut app = App::new("definitely-not-installed-skills-cli".into(), None);
    app.home = fixture::HOME.into();
    app.progress = crate::app::progress_text(
        &inventory_core::ProgressEvent {
            phase: "scan".into(),
            status: "present".into(),
            path: Some(format!("{}/.claude/skills", fixture::HOME)),
            message: Some("3/40".into()),
            completed: Some(3),
        },
        &PathContext::new(fixture::HOME, &[]),
    );
    assert_eq!(app.progress, "Step 3 of 40 · ~/.claude/skills");
    let wide = render(&app, WIDE);
    assert_snapshot("scanning_160x45", &wide);
    let narrow = render(&app, NARROW);
    assert_snapshot("scanning_80x24", &narrow);
    for text in [screen(&wide), screen(&narrow)] {
        assert_eq!(
            text.matches("Step 3 of 40").count(),
            1,
            "the step is shown once: {text}"
        );
        assert!(text.contains("⠋ Scanning…"), "spinner in the footer");
        assert!(text.contains("Esc cancel scan"), "{text}");
        assert!(text.contains("Scanning your skills, MCP servers, and plugins…"));
        assert!(!text.contains("/home/tester"), "paths use ~");
    }
    app.tick = 1;
    assert!(
        screen(&render(&app, NARROW)).contains("⠙ Scanning…"),
        "spinner advances"
    );
}

#[test]
fn client_facet_shows_the_effective_view() {
    let mut app = loaded();
    app.cycle_facet(Facet::Client); // claude, the first client value
    assert_eq!(app.filters.client.as_deref(), Some("claude"));
    let text = screen(&render(&app, WIDE));
    assert!(
        text.contains("CL Claude Code  ✕"),
        "selected client chip: {text}"
    );
    let row = app.selected_row().expect("deploy").clone();
    assert_eq!(row.name, "deploy");
    let lines = detail_lines(
        &row,
        &app.paths,
        Some(("claude", app.effective_of(&row))),
        &Related::default(),
        Palette::ansi(),
        80,
    );
    assert!(
        text_of(&lines).contains("For Claude Code  Loaded"),
        "{}",
        text_of(&lines)
    );
}

#[test]
fn footer_keeps_a_few_contextual_hints() {
    let app = loaded();
    let wide = plain(&footer_line(&app, Palette::ansi(), 160));
    let hints = wide.trim().split("   ").count();
    assert!((4..=6).contains(&hints), "{hints} hints: {wide}");
    assert!(wide.ends_with("? keys"), "{wide}");
    assert!(
        wide.contains(". actions"),
        "one hint for every action: {wide}"
    );
    assert!(
        wide.contains("Space read"),
        "a skill opens the reader: {wide}"
    );
    for rest in ["a add skill", "g views", "c client", "q quit"] {
        assert!(!wide.contains(rest), "{rest} is under ?: {wide}");
    }
    let narrow = plain(&footer_line(&app, Palette::ansi(), 76));
    assert!(narrow.chars().count() <= 76, "{narrow}");
    assert!(
        narrow.contains("Enter details") && narrow.contains("? keys"),
        "{narrow}"
    );
}

#[test]
fn no_color_uses_modifiers_only() {
    let mut app = loaded();
    app.palette = Palette::plain();
    let buffer = render(&app, WIDE);
    for cell in buffer.content() {
        assert_eq!(cell.fg, Color::Reset, "NO_COLOR leaves foregrounds alone");
        assert_eq!(cell.bg, Color::Reset, "NO_COLOR leaves backgrounds alone");
    }
}

#[test]
fn layout_never_uses_rgb_colours() {
    let app = loaded();
    for cell in render(&app, WIDE).content() {
        for color in [cell.fg, cell.bg] {
            assert!(
                !matches!(color, Color::Rgb(..) | Color::Indexed(_)),
                "theme colours only, got {color:?}"
            );
        }
    }
}

fn detail_text(name: &str, page: Page) -> String {
    let snapshot = fixture::snapshot("complete");
    let rows = crate::model::rows_for_page(&snapshot, page);
    let row = rows.iter().find(|row| row.name == name).expect("record");
    text_of(&detail_lines(
        row,
        &PathContext::new(fixture::HOME, &[]),
        None,
        &Related::default(),
        Palette::ansi(),
        80,
    ))
}

fn field_text(label: &str, value: &str) -> String {
    format!("{label:<LABEL_WIDTH$}{value}")
}

#[test]
fn mcp_detail_uses_plugin_wording_and_hides_secret_values() {
    let text = detail_text("github", Page::Mcps);
    for expected in [
        "✕ Disabled  MCP server · http · Global".to_owned(),
        "⚠ Secret in config (value hidden). Move it to an environment variable.".to_owned(),
        field_text("Read by", "CL Claude Code"),
        field_text("URL", "https://api.example.test/mcp"),
        field_text("Keys", "GITHUB_TOKEN"),
        field_text("Source", "Plugin github"),
        field_text("Location", "~/.claude/plugins/github/.mcp.json"),
    ] {
        assert!(text.contains(&expected), "missing `{expected}` in:\n{text}");
    }
    for cut in [
        "OWNERSHIP",
        "CONNECTION",
        "Can disable",
        "Transport",
        "Controlled in",
    ] {
        assert!(!text.contains(cut), "`{cut}` is cut: {text}");
    }
    assert!(!text.contains("/home/tester"), "home must be shortened");
}

#[test]
fn skill_detail_shows_control_context_copies_and_provenance() {
    let text = detail_text("imagegen", Page::Skills);
    assert!(
        text.contains(&field_text("Source", "Codex, built in")),
        "{text}"
    );
    assert!(
        !text.contains("Can remove"),
        "the menu shows what is possible"
    );
    assert!(
        !text.contains("Set enabled = false"),
        "the instruction moved to the menu: {text}"
    );
    assert!(text.contains(&field_text("Copies", "⚠ 2 copies, contents differ")));
    let snapshot = fixture::snapshot("complete");
    let rows = crate::model::rows_for_page(&snapshot, Page::Skills);
    let imagegen = rows
        .iter()
        .find(|row| row.name == "imagegen")
        .expect("imagegen");
    let how = crate::menu::items(imagegen, &[], None)
        .into_iter()
        .find(|item| item.label == "How to turn it off…")
        .expect("how-to item");
    assert!(
        matches!(&how.action, crate::menu::MenuAction::HowTo { text, file } if text.contains("[[skills.config]]") && file.as_deref().is_some_and(|f| f.ends_with(".codex/config.toml"))),
        "{how:?}"
    );

    let text = detail_text("deploy", Page::Skills);
    assert!(text.contains("✓ Active  Skill · Global"), "{text}");
    assert!(text.contains(&field_text("Location", "~/.agents/skills/deploy/SKILL.md")));
    assert!(text.contains(&field_text(
        "Linked from",
        "~/.claude/skills/deploy/SKILL.md"
    )));
    assert!(text.contains(&field_text("Read by", "CL Claude Code   CX Codex")));
    assert!(!text.contains("Client  "), "one label for readers");
    assert!(text.contains(&field_text("Context", "~42 tokens always · ~910 when used")));
    assert!(
        text.contains(&field_text("Source", "You · acme/skills  ✓ matches source")),
        "{text}"
    );
    assert!(
        !text.contains("Lockfile"),
        "the location says where: {text}"
    );
    assert!(
        !text.contains("Read-only evidence"),
        "not repeated per record"
    );

    let text = detail_text("stale", Page::Skills);
    assert!(
        text.contains("~/.claude/plugins/cache/x/3f9a1c…e2d0/SKILL.md"),
        "hash segments are middle-truncated: {text}"
    );
}

#[test]
fn diagnostic_detail_shows_fix() {
    let text = detail_text("unreadable-source", Page::Diagnostics);
    assert!(text.contains(&field_text("Severity", "warning")));
    assert!(text.contains(&field_text("Fix", "Check file permissions")));
}

#[test]
fn client_marks_are_stable_and_terminal_safe() {
    assert_eq!(client_mark("github-copilot"), "CP");
    assert_eq!(client_mark("claude-code"), "CL");
    assert_eq!(client_mark("claude-desktop"), "CD");
    assert_eq!(client_mark("OpenCode"), "OC");
    assert_eq!(client_mark("shared"), "SH");
    assert_eq!(client_mark("gemini-cli"), "GC");
    assert_eq!(client_mark("grok-bot"), "GB");
    assert_eq!(client_mark("grok-build"), "GT");
    assert_eq!(client_mark("windsurf"), "WI");
    // Marks that used to collide.
    assert_eq!(client_mark("cline-cli"), "CN");
    assert_eq!(client_mark("kiro-cli"), "KI");
    assert_eq!(client_mark("kilo-code"), "KL");
}

#[test]
fn scan_time_uses_the_local_offset() {
    assert_eq!(scan_time("2026-01-01T23:30:00Z", Some(60)), "00:30");
    assert_eq!(scan_time("2026-01-01T00:10:00Z", Some(-60)), "23:10");
    assert_eq!(scan_time("2026-01-01T09:05:00Z", None), "09:05 UTC");
    assert_eq!(scan_time("2026-01-01T09:05:00+02:00", None), "09:05");
    assert_eq!(scan_time("", None), "");
}

#[test]
fn manage_outcome_survives_the_rescan() {
    let mut app = loaded();
    app.manage_outcome = Some("update deploy: nothing was run".into());
    app.apply_test_result(ScanResult {
        snapshot: Some(fixture::snapshot("complete")),
        warning: None,
        error: None,
    });
    assert_eq!(
        app.message.as_deref(),
        Some("update deploy: nothing was run")
    );
    assert!(screen(&render(&app, WIDE)).contains("update deploy: nothing was run"));
    assert_eq!(app.manage_outcome, None);
}

fn select(app: &mut App, page: Page, name: &str) {
    app.set_page(page);
    app.selected = app
        .visible_rows
        .iter()
        .position(|row| row.name == name)
        .unwrap_or_else(|| panic!("no {name} on {page:?}"));
}

fn inspector(app: &App) -> String {
    let row = app.selected_row().expect("selection");
    let related = Related {
        plugin: app.plugin_of(row),
        children: app.plugin_children(row),
        logos: None,
        readers: app.reader_states(row),
        update: app.has_update(row),
        ..Related::default()
    };
    text_of(&detail_lines(
        row,
        &app.paths,
        None,
        &related,
        Palette::ansi(),
        80,
    ))
}

#[test]
fn plugins_list_their_contents_and_children_link_back() {
    let mut app = loaded();
    select(&mut app, Page::Plugins, "github");
    let row = app.selected_row().expect("plugin").clone();
    assert_eq!(row.parts, ["1 MCP server", "LSP servers", "commands"]);
    assert_eq!(
        subtitle(&row, &app.paths),
        "1 MCP server · LSP servers · commands"
    );
    let text = inspector(&app);
    assert!(
        text.contains(&field_text(
            "Contents",
            "1 MCP server · LSP servers · commands"
        )),
        "{text}"
    );
    assert!(text.contains("MCP SERVERS"), "contents heading: {text}");
    assert!(text.contains("○ github"), "child listed: {text}");

    select(&mut app, Page::Mcps, "github");
    let text = inspector(&app);
    assert!(
        text.contains(&field_text("Source", "Plugin github")),
        "{text}"
    );
    app.open_menu();
    let menu = app.menu.take().expect("menu");
    assert!(
        menu.items
            .iter()
            .any(|item| item.label == "Go to plugin github"),
        "{menu:?}"
    );
    // Not related by name: the deploy skill has no plugin.
    select(&mut app, Page::Skills, "deploy");
    app.open_menu();
    let menu = app.menu.take().expect("menu");
    assert!(menu.by_key('p').is_none(), "{menu:?}");
}

#[test]
fn actions_menu_at_both_sizes() {
    let mut app = manage_app();
    select(&mut app, Page::Skills, "deploy");
    // As if the skills CLI had installed it: update and remove apply.
    let index = app.selected;
    if let Some(control) = app.visible_rows[index].control.as_mut() {
        control.installer = Some("skills".into());
    }
    app.open_menu();
    let wide = render(&app, WIDE);
    assert_snapshot("menu_160x45", &wide);
    let text = screen(&wide);
    assert!(text.contains("Add to agent…"), "{text}");
    assert!(
        text.contains("Remove…") || text.contains("Unlink"),
        "{text}"
    );
    assert!(
        text.contains("Enter run"),
        "footer says what Enter does: {text}"
    );
    assert_snapshot("menu_80x24", &render(&app, NARROW));
    let danger = app
        .menu
        .as_ref()
        .map(|menu| {
            menu.items
                .iter()
                .skip_while(|item| item.group != crate::menu::MenuGroup::Danger)
                .all(|item| item.group == crate::menu::MenuGroup::Danger)
        })
        .unwrap_or_default();
    assert!(danger, "danger items come last");
}

#[test]
fn p_jumps_to_the_plugin() {
    let mut app = loaded();
    app.jump_to_plugin();
    assert_eq!(app.page, Page::Skills, "no plugin, no jump");
    assert_eq!(
        app.message.as_deref(),
        Some("The selected item did not come with a plugin")
    );

    select(&mut app, Page::Mcps, "github");
    app.search = "github".into();
    app.jump_to_plugin();
    assert_eq!(app.page, Page::Plugins);
    let row = app.selected_row().expect("plugin selected");
    assert_eq!(
        (row.kind.as_str(), row.id.as_str()),
        ("plugin", "plugin:github")
    );
}

/// The fixture with installed clients and their global skills folders, so
/// the manage overlays have targets.
fn manage_app() -> App {
    let mut value = fixture::snapshot_json("complete");
    value["scan"]["detectedClients"] = serde_json::json!(["claude", "codex", "cursor"]);
    value["scan"]["clientSkillDirs"] = serde_json::json!({
        "claude": format!("{}/.claude/skills", fixture::HOME),
        "cursor": format!("{}/.cursor/skills", fixture::HOME),
    });
    let mut app = App::with_launch(
        "definitely-not-installed-skills-cli".into(),
        None,
        Launch {
            owner: Owner::All,
            ..Launch::default()
        },
    );
    app.home = fixture::HOME.into();
    app.apply_test_result(ScanResult {
        snapshot: Some(serde_json::from_value(value).expect("snapshot decodes")),
        warning: None,
        error: None,
    });
    app
}

#[test]
fn install_overlay_renders_fields_clients_and_errors() {
    let mut app = manage_app();
    app.open_form(crate::forms::FormKind::InstallSkill);
    for c in "acme/skills".chars() {
        app.form.as_mut().expect("form").type_char(c);
    }
    let wide = render(&app, WIDE);
    assert_snapshot("install_160x45", &wide);
    let text = screen(&wide);
    for expected in [
        "Install skill",
        "Source",
        "acme/skills█",
        "[x] Claude Code",
        "[x] Codex",
        "[x] Grok Build (Cursor)",
        "Enter shows the plan · Esc cancels",
        "Enter show plan",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
    let narrow = render(&app, NARROW);
    assert_snapshot("install_80x24", &narrow);
    assert!(screen(&narrow).contains("[x] Grok Build (Cursor)"));

    // A refused value stays in the form with the reason.
    let form = app.form.as_mut().expect("form");
    form.fields[0].value = "https://u:p@example.test/x".into();
    app.submit_form();
    assert!(app.pending_manage.is_none());
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("URLs with credentials are refused"), "{text}");

    app.form.as_mut().expect("form").fields[0].value = "acme/skills".into();
    app.submit_form();
    assert!(app.form.is_none());
    assert_eq!(
        app.pending_manage.take().map(|request| request.args),
        Some(
            [
                "skills",
                "add",
                "acme/skills",
                "--global",
                "--agent",
                "claude",
                "--agent",
                "codex",
                "--agent",
                "cursor"
            ]
            .map(String::from)
            .to_vec()
        )
    );
}

#[test]
fn link_picker_lists_only_installed_clients_that_do_not_read_the_skill() {
    let mut app = manage_app();
    select(&mut app, Page::Skills, "deploy");
    app.open_menu();
    let menu = app.menu.take().expect("menu");
    assert!(
        menu.items.iter().any(|item| item.label == "Add to agent…"),
        "{menu:?}"
    );
    app.open_link_picker();
    let picker = app.picker.as_ref().expect("picker");
    assert_eq!(picker.options, vec!["cursor".to_owned()]);
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("Link deploy to client"), "{text}");
    assert!(
        text.contains("› Grok Build (Cursor)") && text.contains("  cursor"),
        "{text}"
    );
    app.confirm_picker();
    assert_eq!(
        app.pending_manage.take().map(|request| request.args),
        Some(
            ["link", "deploy", "--to", "cursor"]
                .map(String::from)
                .to_vec()
        )
    );
}

#[test]
fn manage_keys_explain_when_the_row_offers_nothing() {
    let mut app = manage_app();
    select(&mut app, Page::Skills, "deploy");
    app.open_unlink();
    assert!(app.pending_manage.is_none() && app.picker.is_none());
    assert!(
        app.message
            .as_deref()
            .is_some_and(|message| message.contains("Only links you made")),
        "{:?}",
        app.message
    );
    select(&mut app, Page::Mcps, "github");
    app.request_manage(crate::manage::ManageAction::Remove);
    assert!(app.pending_manage.is_none());
    assert!(
        app.message
            .as_deref()
            .is_some_and(|message| message.contains("Only MCP servers you added")),
        "{:?}",
        app.message
    );
    app.request_global(crate::manage::update_all_request());
    assert_eq!(
        app.pending_manage.take().map(|request| request.args),
        Some(["skills", "update", "--global"].map(String::from).to_vec())
    );
}

fn app_from(value: serde_json::Value, launch: Launch) -> App {
    let mut app = App::with_launch("definitely-not-installed-skills-cli".into(), None, launch);
    app.home = fixture::HOME.into();
    app.apply_test_result(ScanResult {
        snapshot: Some(serde_json::from_value(value).expect("snapshot decodes")),
        warning: None,
        error: None,
    });
    app
}

#[test]
fn empty_states_name_the_filter_and_celebrate_no_issues() {
    let mut app = app_with(Launch {
        owner: Owner::All,
        search: "imagegen".into(),
        ..Launch::default()
    });
    app.filters.client = Some("claude".into());
    app.rebuild_rows();
    let text = screen(&render(&app, WIDE));
    assert!(
        text.contains("Nothing matches “imagegen” for Claude Code."),
        "{text}"
    );
    assert!(text.contains("x clears filters"), "{text}");
    assert!(
        text.contains("Skills 0/2"),
        "tabs count matches out of the total: {text}"
    );

    app.search.clear();
    app.filters.client = Some("cursor".into());
    app.rebuild_rows();
    let text = screen(&render(&app, NARROW));
    let expected = format!("Nothing here for {}.", client_label("cursor"));
    assert!(text.contains(&expected), "{text}");

    let mut value = fixture::snapshot_json("complete");
    value["diagnostics"] = serde_json::json!([]);
    let app = app_from(
        value,
        Launch {
            page: Page::Diagnostics,
            ..Launch::default()
        },
    );
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("No issues"), "{text}");
    assert!(
        text.contains("The last scan parsed every config."),
        "{text}"
    );
}

#[test]
fn rows_keep_state_warning_and_copies_apart() {
    let app = app_with(Launch {
        page: Page::Mcps,
        owner: Owner::All,
        ..Launch::default()
    });
    let text = screen(&render(&app, WIDE));
    let github = text
        .lines()
        .find(|line| line.contains("○ github"))
        .expect("github row");
    assert!(
        github.contains("✕ off  ⚠ secret"),
        "state and warning are separate columns: {github}"
    );

    let app = app_with(Launch {
        owner: Owner::Inactive,
        ..Launch::default()
    });
    let text = screen(&render(&app, WIDE));
    let stale = text
        .lines()
        .find(|line| line.contains("◌ stale"))
        .expect("stale row");
    let row_part = stale.split('│').next().unwrap_or_default();
    assert!(
        !row_part.contains("inactive"),
        "the Inactive tab already says it: {stale}"
    );
}

#[test]
fn mcp_commands_show_the_home_as_tilde() {
    let mut value = fixture::snapshot_json("complete");
    value["mcps"][0]["transport"] = serde_json::json!("stdio");
    value["mcps"][0]["endpoint"] = serde_json::json!(format!(
        "{0}/bin/gh-mcp --config {0}/.config/gh.json",
        fixture::HOME
    ));
    let app = app_from(
        value,
        Launch {
            page: Page::Mcps,
            owner: Owner::All,
            ..Launch::default()
        },
    );
    let text = screen(&render(&app, WIDE));
    assert!(
        text.contains("~/bin/gh-mcp --config ~/.config/gh.json"),
        "{text}"
    );
    assert!(!text.contains(fixture::HOME), "{text}");
}

#[test]
fn footer_keys_are_keycaps() {
    let app = loaded();
    let line = footer_line(&app, themed(), 160);
    let cap = line
        .spans
        .iter()
        .find(|span| span.content.trim() == "?")
        .expect("help key");
    assert_eq!(cap.content, " ? ", "padded keycap");
    assert_eq!(cap.style.bg, Some(Color::Rgb(0x13, 0x1a, 0x3a)));
    let label = line
        .spans
        .iter()
        .find(|span| span.content == " keys")
        .expect("label");
    assert_eq!(label.style.bg, None, "labels sit on the page");

    let rounded = footer_line(&app, themed().with_rounded(true), 160);
    let text = plain(&rounded);
    assert!(text.contains("\u{e0b6}?\u{e0b4} keys"), "{text}");
    assert!(
        !plain(&footer_line(&app, Palette::ansi(), 160)).contains('\u{e0b6}'),
        "no Powerline glyphs outside a theme"
    );
}

fn hit_of(app: &App, buffer: &Buffer, needle: &str) -> Option<Hit> {
    let y = row_of(buffer, needle);
    let line = (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect::<String>();
    let at = line.find(needle).expect("needle");
    let x = line[..at].chars().count() as u16;
    hit_at(app, x, y)
}

#[test]
fn clickable_elements_register_hits() {
    let app = loaded();
    let buffer = render(&app, WIDE);
    assert_eq!(
        hit_of(&app, &buffer, "Skills 2"),
        Some(Hit::Kind(Page::Skills))
    );
    assert_eq!(hit_of(&app, &buffer, "MCP 1"), Some(Hit::Kind(Page::Mcps)));
    assert_eq!(
        hit_of(&app, &buffer, "Built-in 1"),
        Some(Hit::Owner(Owner::Harness))
    );
    assert_eq!(
        hit_of(&app, &buffer, "All clients"),
        Some(Hit::Client(None))
    );
    assert_eq!(
        hit_of(&app, &buffer, "CX Codex"),
        Some(Hit::Client(Some("codex".into())))
    );
    assert_eq!(hit_of(&app, &buffer, "deploy summary"), Some(Hit::Row(0)));
    assert_eq!(hit_of(&app, &buffer, "imagegen  ~"), Some(Hit::Row(1)));
    assert_eq!(hit_of(&app, &buffer, "+ Add"), Some(Hit::Add));
    assert_eq!(hit_of(&app, &buffer, "Rescan"), Some(Hit::Rescan));
    assert_eq!(hit_of(&app, &buffer, "Search names"), Some(Hit::Search));
    assert_eq!(hit_of(&app, &buffer, "Linked from"), Some(Hit::Detail));

    // Narrow terminals have the same targets in their one-row header.
    let narrow = render(&app, NARROW);
    assert_eq!(
        hit_of(&app, &narrow, "Yours 1"),
        Some(Hit::Owner(Owner::Mine))
    );
    assert_eq!(hit_of(&app, &narrow, "+ Add"), Some(Hit::Add));

    // An overlay is on top of everything under it.
    let mut app = loaded();
    app.toggle_help();
    let buffer = render(&app, WIDE);
    assert_eq!(hit_of(&app, &buffer, "Keys"), Some(Hit::Overlay));
}

#[test]
fn logo_cells_replace_badges_when_images_are_on() {
    let mut app = loaded();
    app.palette = themed();
    app.logos = Some(crate::logos::Logos::new(
        crate::logos::Mode::Kitty,
        (10, 20),
        Color::Rgb(6, 11, 30),
    ));
    let buffer = render(&app, WIDE);
    let text = screen(&buffer);
    assert!(text.contains('\u{10EEEE}'), "placeholders drawn");
    assert!(!text.contains("CL CX"), "no letter badges");
    // Overlays fade the page but keep logo colours (they are image ids).
    let colors = |buffer: &Buffer| {
        buffer
            .content()
            .iter()
            .filter(|cell| cell.symbol().starts_with('\u{10EEEE}'))
            .map(|cell| cell.fg)
            .collect::<Vec<_>>()
    };
    let before = colors(&buffer);
    app.toggle_help();
    let after = colors(&render(&app, WIDE));
    assert!(!after.is_empty() && after.iter().all(|color| before.contains(color)));
}

#[test]
fn readers_with_the_item_off_get_faded_logos() {
    let p = themed();
    let marks = vec![
        ("CL".to_owned(), "claude".to_owned()),
        ("CX".to_owned(), "codex".to_owned()),
    ];
    let off = BTreeSet::from(["codex".to_owned()]);
    let id_low_byte = |span: &Span| match span.style.fg {
        Some(Color::Rgb(_, _, b)) => b,
        other => panic!("image id expected, got {other:?}"),
    };
    let kitty =
        crate::logos::Logos::new(crate::logos::Mode::Kitty, (10, 20), Color::Rgb(6, 11, 30));
    let spans = chip_spans(&marks, &off, Some(&kitty), p);
    assert_eq!(id_low_byte(&spans[0]) & 0x80, 0, "Claude on: plain image");
    assert_eq!(
        id_low_byte(&spans[2]) & 0x80,
        0x80,
        "Codex off: dimmed image"
    );
    let glyphs = crate::logos::Logos::glyphs();
    let spans = chip_spans(&marks, &off, Some(&glyphs), p);
    assert!(!spans[0].style.add_modifier.contains(Modifier::DIM));
    assert!(spans[2].content.starts_with('\u{EC81}'));
    assert!(spans[2].style.add_modifier.contains(Modifier::DIM));
    // Badges keep the muted monogram.
    let spans = chip_spans(&marks, &off, None, p);
    assert_eq!(spans[2].content, "CX");
    assert!(spans[2].style.add_modifier.contains(Modifier::DIM));
}

#[test]
fn glyph_mode_draws_nerd_font_marks_and_keeps_other_badges() {
    let mut app = loaded();
    app.palette = themed();
    app.logos = Some(crate::logos::Logos::glyphs());
    let buffer = render(&app, WIDE);
    let text = screen(&buffer);
    assert!(text.contains('\u{EC82}'), "Claude mark");
    assert!(text.contains('\u{EC81}'), "Codex mark");
    assert!(!text.contains('\u{10EEEE}'), "no image placeholders");
    let claude = buffer
        .content()
        .iter()
        .find(|cell| cell.symbol() == "\u{EC82}")
        .expect("claude glyph cell");
    assert_eq!(claude.fg, app.palette.client("claude").fg.expect("colour"));
}

/// `deploy` switchable for Codex (on) and Claude Code (off in its own
/// settings); Cursor reads it too but has no switch.
fn toggle_app() -> App {
    let mut value = fixture::snapshot_json("complete");
    value["skills"][0]["compatibleClients"] = serde_json::json!(["codex", "cursor"]);
    value["skills"][0]["control"]["toggleFor"] = serde_json::json!(["codex"]);
    value["skills"][1]["control"]["toggleFor"] = serde_json::json!(["claude"]);
    value["skills"][1]["control"]["state"] = serde_json::json!("disabled");
    value["skills"][1]["control"]["disabledFor"] = serde_json::json!(["claude"]);
    let mut app = loaded();
    app.apply_test_result(ScanResult {
        snapshot: Some(serde_json::from_value(value).expect("snapshot decodes")),
        warning: None,
        error: None,
    });
    app
}

fn read_by_spans(app: &App, p: Palette) -> Vec<Span<'static>> {
    let row = app.selected_row().expect("selection");
    let related = Related {
        plugin: app.plugin_of(row),
        children: app.plugin_children(row),
        logos: None,
        readers: app.reader_states(row),
        update: app.has_update(row),
        ..Related::default()
    };
    detail_lines(row, &app.paths, None, &related, p, 80)
        .into_iter()
        .find(|line| plain(line).starts_with("Read by"))
        .expect("Read by line")
        .spans
}

fn name_style(spans: &[Span<'_>], name: &str) -> Style {
    spans
        .iter()
        .find(|span| span.content.trim() == name)
        .unwrap_or_else(|| panic!("no {name} chip"))
        .style
}

#[test]
fn read_by_marks_readers_turned_off_without_moving_them() {
    let mut app = toggle_app();
    select(&mut app, Page::Skills, "deploy");
    let p = Palette::ansi();
    let spans = read_by_spans(&app, p);
    // Same text as without switches: the state is style only.
    let text = |spans: &[Span<'_>]| plain(&Line::from(spans.to_vec()));
    let mut before = loaded();
    select(&mut before, Page::Skills, "deploy");
    let unchanged = read_by_spans(&before, p);
    assert_eq!(
        text(&unchanged),
        field_text("Read by", "CL Claude Code   CX Codex")
    );
    assert_eq!(
        text(&spans),
        field_text(
            "Read by",
            "CL Claude Code   CX Codex   CU Grok Build (Cursor)"
        )
    );
    let claude = name_style(&spans, "Claude Code");
    assert_eq!(claude, p.muted().add_modifier(Modifier::DIM));
    assert!(
        inspector(&app).contains(&field_text("", "Off in Claude Code")),
        "{}",
        inspector(&app)
    );
    // Switchable and on, and unsupported, render exactly as before.
    assert_eq!(name_style(&spans, "Codex"), p.text());
    assert_eq!(name_style(&spans, "Grok Build (Cursor)"), p.text());
    assert_eq!(name_style(&unchanged, "Claude Code"), p.text());
    // The actions menu offers it only where a switch exists.
    let offers = |app: &mut App| {
        app.open_menu();
        let menu = app.menu.take().expect("menu");
        menu.items.iter().any(|item| item.key() == Some('T'))
    };
    assert!(offers(&mut app));
    assert!(!offers(&mut before));

    // Without colour the names keep their places; off is dimmed.
    let plain_spans = read_by_spans(&app, Palette::plain());
    assert_eq!(
        plain(&Line::from(plain_spans.clone())),
        field_text("Read by", "Claude Code, Codex, Grok Build (Cursor)")
    );
    assert!(
        name_style(&plain_spans, "Claude Code")
            .add_modifier
            .contains(Modifier::DIM)
    );
}

#[test]
fn read_by_dims_readers_whose_plugin_is_off() {
    let mut app = loaded();
    select(&mut app, Page::Mcps, "github");
    let p = Palette::ansi();
    let spans = read_by_spans(&app, p);
    assert_eq!(
        name_style(&spans, "Claude Code"),
        p.muted().add_modifier(Modifier::DIM)
    );
    assert!(
        inspector(&app).contains("Off in Claude Code (its plugin is off)"),
        "{}",
        inspector(&app)
    );
    app.open_toggle();
    assert!(app.pending_manage.is_none() && app.picker.is_none());
    assert!(
        app.message
            .as_deref()
            .is_some_and(|m| m.contains("turn the plugin off instead")),
        "{:?}",
        app.message
    );
}

#[test]
fn t_offers_one_entry_per_switchable_reader() {
    let mut app = toggle_app();
    select(&mut app, Page::Skills, "deploy");
    app.open_toggle();
    let picker = app.picker.as_ref().expect("picker for two agents");
    assert_eq!(picker.options, ["claude", "codex"]);
    assert_eq!(
        picker.labels,
        ["Turn on for Claude Code", "Turn off for Codex"]
    );
    assert!(screen(&render(&app, WIDE)).contains("Turn on for Claude Code"));
    app.picker.as_mut().expect("picker").move_by(1);
    app.confirm_picker();
    assert_eq!(
        app.pending_manage.take().map(|request| request.args),
        Some(
            ["skills", "disable", "deploy", "--client", "codex"]
                .map(String::from)
                .to_vec()
        )
    );

    // One switchable reader goes straight to the dry run.
    let mut value = fixture::snapshot_json("complete");
    value["skills"][0]["control"]["toggleFor"] = serde_json::json!(["codex"]);
    app.apply_test_result(ScanResult {
        snapshot: Some(serde_json::from_value(value).expect("decodes")),
        warning: None,
        error: None,
    });
    select(&mut app, Page::Skills, "deploy");
    app.open_toggle();
    assert!(app.picker.is_none());
    assert_eq!(
        app.pending_manage.take().map(|request| request.label),
        Some("Turn off deploy for Codex".into())
    );
}

#[test]
fn remove_asks_where_when_there_is_more_than_one_place() {
    let mut app = toggle_app();
    select(&mut app, Page::Skills, "deploy");
    let index = app.selected;
    if let Some(control) = app.visible_rows[index].control.as_mut() {
        control.installer = Some("skills".into());
    }
    let row = app.selected_row().expect("deploy").clone();
    // The picker finds its row again among the records.
    for record in app.records.iter_mut().filter(|r| r.id == row.id) {
        record.control.clone_from(&row.control);
    }
    let snapshot = app.snapshot.clone().expect("snapshot");
    let places = crate::manage::remove_places(&row, &snapshot);
    let choices = places.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>();
    assert!(choices.contains(&"skills"), "{places:?}");
    assert!(
        choices.iter().any(|c| c.starts_with("off:")),
        "the reversible alternative is offered: {places:?}"
    );
    app.request_manage(crate::manage::ManageAction::Remove);
    let picker = app.picker.clone().expect("where picker");
    assert_eq!(picker.title, "Remove deploy from…");
    let text = screen(&render(&app, WIDE));
    assert!(
        text.contains("Remove for every agent (skills CLI)"),
        "{text}"
    );
    assert!(
        text.contains("› Only turn off for"),
        "starts on the reversible choice: {text}"
    );
    assert!(
        picker.options[picker.selected].starts_with("off:"),
        "{picker:?}"
    );
    let skills = picker
        .options
        .iter()
        .position(|o| o == "skills")
        .expect("skills");
    app.picker.as_mut().expect("picker").selected = skills;
    app.confirm_picker();
    assert_eq!(
        app.pending_manage.take().map(|request| request.args),
        Some(
            ["skills", "remove", "deploy", "--global"]
                .map(String::from)
                .to_vec()
        )
    );
    // One place and no alternative: D runs it directly, as before.
    let mut app = loaded();
    select(&mut app, Page::Skills, "deploy");
    app.request_manage(crate::manage::ManageAction::Remove);
    assert!(app.picker.is_none());
}

#[test]
fn how_to_names_the_file_and_plan_footer_needs_a_change() {
    let mut app = manage_app();
    select(&mut app, Page::Skills, "imagegen");
    app.open_menu();
    let index = app
        .menu
        .as_ref()
        .and_then(|m| m.items.iter().position(|i| i.key().is_none()))
        .expect("how-to item");
    app.menu.as_mut().expect("menu").selected = index;
    assert_eq!(app.choose_menu(None), None);
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("Edit ~/.codex/config.toml"), "{text}");
    assert!(text.contains("y copy the instruction"), "{text}");

    // With Add to agent… the menu can change something: the footer shows.
    app.menu.as_mut().expect("menu").info = None;
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("Changes show the plan"), "{text}");
    // No installed client to link to and no switch: nothing changes.
    let mut app = loaded();
    app.set_owner(Owner::All);
    select(&mut app, Page::Skills, "imagegen");
    app.open_menu();
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("How to turn it off…"), "{text}");
    assert!(!text.contains("Changes show the plan"), "{text}");
}

#[test]
fn removals_are_red_in_the_where_picker() {
    let mut app = toggle_app();
    select(&mut app, Page::Skills, "deploy");
    let index = app.selected;
    if let Some(control) = app.visible_rows[index].control.as_mut() {
        control.installer = Some("skills".into());
    }
    app.request_manage(crate::manage::ManageAction::Remove);
    let buffer = render(&app, WIDE);
    let p = app.palette;
    let y = row_of(&buffer, "Remove for every agent");
    let line = (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect::<String>();
    let x = line[..line.find("Remove for").expect("label")]
        .chars()
        .count() as u16;
    assert_eq!(buffer[(x, y)].fg, p.error().fg.unwrap_or_default());
    let y = row_of(&buffer, "Only turn off for");
    let line = (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect::<String>();
    let x = line[..line.find("Only turn").expect("label")]
        .chars()
        .count() as u16;
    assert_ne!(buffer[(x, y)].fg, p.error().fg.unwrap_or_default());
}

#[test]
fn a_linked_only_skill_lists_unlink_once() {
    let mut value = fixture::snapshot_json("complete");
    value["scan"]["detectedClients"] = serde_json::json!(["claude", "codex"]);
    value["scan"]["clientSkillDirs"] = serde_json::json!({
        "claude": format!("{}/.claude/skills", fixture::HOME),
    });
    for skill in value["skills"].as_array_mut().expect("skills") {
        if skill["name"] == "deploy" {
            skill["control"]["installedBy"] = serde_json::json!("user");
        }
    }
    let mut app = app_from(
        value,
        Launch {
            owner: Owner::All,
            ..Launch::default()
        },
    );
    select(&mut app, Page::Skills, "deploy");
    let row = app.selected_row().expect("deploy").clone();
    let keys = app.snapshot_keys(&row);
    assert!(keys.iter().any(|(key, _)| *key == "U"), "{keys:?}");
    assert!(!keys.iter().any(|(key, _)| *key == "D"), "{keys:?}");
    app.open_menu();
    let menu = app.menu.take().expect("menu");
    let danger = menu
        .items
        .iter()
        .filter(|i| i.group == crate::menu::MenuGroup::Danger)
        .map(|i| i.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(danger, ["Unlink from agent…"]);
}

#[test]
fn updated_row_shows_lock_days() {
    assert_eq!(
        updated_value("2026-12-01T18:40:12.000Z", "2026-11-02T09:15:00Z").as_deref(),
        Some("2026-12-01 · installed 2026-11-02")
    );
    assert_eq!(
        updated_value("2026-12-01T18:40:12Z", "2026-12-01T09:00:00Z").as_deref(),
        Some("2026-12-01")
    );
    assert_eq!(
        updated_value("", "2026-11-02T09:15:00Z").as_deref(),
        Some("2026-11-02")
    );
    assert_eq!(updated_value("", ""), None);
    assert_eq!(updated_value("yesterday", ""), None);
}

/// The fixture with a second plugin skill, so github brings two skills and
/// an MCP server.
fn plugin_app() -> App {
    let mut value = fixture::snapshot_json("complete");
    let skills = value["skills"].as_array_mut().expect("skills");
    for (id, name) in [("skill:p1", "pr-review"), ("skill:p2", "triage")] {
        let mut skill = skills[0].clone();
        skill["id"] = serde_json::json!(id);
        skill["name"] = serde_json::json!(name);
        skill["summary"] = serde_json::json!(format!("{name} summary"));
        skill["path"] = serde_json::json!(format!(
            "{}/.claude/plugins/github/skills/{name}/SKILL.md",
            fixture::HOME
        ));
        skill["canonicalPath"] = skill["path"].clone();
        skill["fingerprint"] = serde_json::json!(id);
        skill["contentFingerprint"] = serde_json::json!(id);
        skill["group"] = serde_json::Value::Null;
        skill["lockfileProvenance"] = serde_json::Value::Null;
        skill["control"] = serde_json::json!({
            "installedBy": "plugin", "installer": "github", "state": "active",
            "pluginId": "plugin:github", "canDisable": "via-plugin", "canRemove": "via-plugin",
        });
        skills.push(skill);
    }
    app_from(
        value,
        Launch {
            owner: Owner::All,
            page: Page::Plugins,
            ..Launch::default()
        },
    )
}

#[test]
fn plugin_rows_are_one_line_with_counts_and_contents_open_in_place() {
    let mut app = plugin_app();
    assert_eq!(app.page, Page::Plugins);
    let wide = render(&app, WIDE);
    assert_snapshot("plugins_160x45", &wide);
    let text = screen(&wide);
    let row = text
        .lines()
        .find(|line| line.contains("● github"))
        .expect("plugin row");
    assert!(row.contains("2 skills  1 MCP"), "{row}");
    let below = text
        .lines()
        .skip_while(|line| !line.contains("● github"))
        .nth(1)
        .unwrap_or_default();
    assert!(
        !below.contains("summary") && !below.contains("pr-review"),
        "no subtitle or child rows under a plugin: {below}"
    );
    assert!(
        text.contains("SKILLS") && text.contains("MCP SERVERS"),
        "{text}"
    );

    // → moves into the contents, ↓ moves the cursor, Enter opens the entry
    // in the inspector's place, Esc steps back each time.
    app.enter_contents();
    app.move_contents(1);
    assert_eq!(
        app.contents_entry().map(|r| r.name.as_str()),
        Some("triage")
    );
    assert_snapshot("plugins_contents_160x45", &render(&app, WIDE));
    app.open_contents_entry(None);
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("Esc back to github"), "{text}");
    assert!(text.contains("triage summary"), "{text}");
    assert!(
        text.contains("Plugin github"),
        "the entry's own source: {text}"
    );
    app.escape();
    assert_eq!(app.contents.map(|c| c.entry_open), Some(false));
    app.escape();
    assert!(app.contents.is_none());
    assert_eq!(app.selected_row().map(|r| r.name.as_str()), Some("github"));

    // Narrow: the list, then the plugin's details, then an entry.
    let narrow = render(&app, NARROW);
    assert_snapshot("plugins_80x24", &narrow);
    app.toggle_detail();
    app.enter_contents();
    app.open_contents_entry(Some(2));
    assert_eq!(
        app.contents_entry().map(|r| r.name.as_str()),
        Some("github")
    );
    let narrow = render(&app, NARROW);
    assert_snapshot("plugins_entry_80x24", &narrow);
    assert!(screen(&narrow).contains("Esc back to github"));
    // Selecting another record leaves the contents.
    app.move_selection(1);
    assert!(app.contents.is_none());
}

/// After a check: the ↑ badge on the row, the status-line hint, and the
/// inspector's "Update available · u".
#[test]
fn update_check_marks_rows_status_and_inspector() {
    let mut app = app_from(fixture::snapshot_json("complete"), Launch::default());
    select(&mut app, Page::Skills, "deploy");
    // As if the skills CLI had installed it, so `u` applies.
    for rows in [&mut app.records, &mut app.all_rows, &mut app.visible_rows] {
        for row in rows.iter_mut().filter(|row| row.name == "deploy") {
            if let Some(control) = row.control.as_mut() {
                control.installer = Some("skills".into());
            }
        }
    }
    let row = app.selected_row().expect("deploy").clone();
    assert!(
        crate::manage::can_manage(&row),
        "fixture deploy is skills-CLI owned"
    );
    assert!(!app.has_update(&row));
    app.updates = Some(crate::updates::SkillUpdates {
        checked_at: "2026-12-10T10:00:00Z".into(),
        names: ["deploy".to_owned()].into_iter().collect(),
        new_in_sources: 0,
        failed_sources: vec!["owner/two".into()],
        last_failure: None,
    });
    assert!(app.has_update(&row));
    assert_eq!(app.update_count(), 1);
    assert!(inspector(&app).contains("Update available"));
    let p = Palette::ansi();
    let status = super::status_spans(&app, p, false)
        .iter()
        .map(|s| s.content.to_string())
        .collect::<String>();
    assert!(status.contains("↑ 1 update"), "{status}");
    assert!(status.contains("update all"), "{status}");
    assert!(status.contains("1 source couldn't be checked"), "{status}");
    // The hint is not a scan message.
    assert!(!status.contains("showing previous"), "{status}");
    let lines = super::list_lines(&app, p, 120, false)
        .iter()
        .map(|l| super::plain(&l.line))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(lines.contains("↑ update"), "{lines}");

    // A failed source still shows when nothing needs an update.
    if let Some(updates) = app.updates.as_mut() {
        updates.names.clear();
    }
    let status = super::status_spans(&app, p, false)
        .iter()
        .map(|s| s.content.to_string())
        .collect::<String>();
    assert!(
        status.contains("All checked skills are up to date"),
        "{status}"
    );
    assert!(status.contains("1 source couldn't be checked"), "{status}");
}

#[test]
fn rescan_progress_is_a_corner_overlay_with_cancel() {
    let mut app = loaded();
    app.refresh();
    app.progress = "Step 12 of 40 · ~/.claude/skills".into();
    let wide = render(&app, WIDE);
    assert_snapshot("rescan_160x45", &wide);
    let narrow = render(&app, NARROW);
    assert_snapshot("rescan_80x24", &narrow);
    for (buffer, (width, height)) in [(&wide, WIDE), (&narrow, NARROW)] {
        let text = screen(buffer);
        let y = row_of(buffer, "Scanning…");
        assert!(y > height / 2, "the overlay sits at the bottom: {text}");
        let line = text.lines().nth(usize::from(y)).unwrap_or_default();
        assert!(line.contains("Esc cancel"), "{line}");
        assert!(
            line.trim_end().len() >= usize::from(width) - 6,
            "right-aligned: {line}"
        );
        assert!(text.contains("Step 12 of 40"), "the step: {text}");
        assert!(text.contains('━'), "a moving progress bar: {text}");
        assert!(text.contains("deploy"), "the list stays visible: {text}");
    }
    app.tick = 3;
    assert!(
        screen(&render(&app, WIDE)).contains("⠸ Scanning…"),
        "the spinner turns"
    );
}

#[test]
fn a_failed_rescan_keeps_the_list_and_offers_rescan() {
    let mut app = loaded();
    app.status = AppStatus::Error;
    app.message = Some("loadglass exited with status 2: config unreadable".into());
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("Rescan failed"), "{text}");
    assert!(text.contains("unreadable"), "{text}");
    assert!(
        text.contains("r rescan") && text.contains("Esc dismiss"),
        "{text}"
    );
    assert_eq!(
        text.matches("status 2").count(),
        1,
        "the error is not repeated in the footer"
    );
    assert!(text.contains("deploy"), "the previous list stays: {text}");
    app.escape();
    let text = screen(&render(&app, WIDE));
    assert!(!text.contains("Rescan failed"), "Esc dismisses it");
}

#[test]
fn selected_tabs_and_chips_are_reversed_without_a_theme() {
    let app = loaded();
    let buffer = render(&app, WIDE);
    let tabs = row_of(&buffer, "Skills 2");
    let at = (0..buffer.area.width)
        .find(|x| buffer[(*x, tabs)].symbol() == "S")
        .expect("Skills tab");
    assert!(buffer[(at, tabs)].modifier.contains(Modifier::REVERSED));
    assert!(buffer[(at - 1, tabs)].modifier.contains(Modifier::REVERSED));
    let mcp = (at..buffer.area.width)
        .find(|x| buffer[(*x, tabs)].symbol() == "M")
        .expect("MCP tab");
    assert!(!buffer[(mcp, tabs)].modifier.contains(Modifier::REVERSED));
    let chips = row_of(&buffer, "All clients");
    let all = (0..buffer.area.width)
        .find(|x| buffer[(*x, chips)].symbol() == "A")
        .expect("All clients");
    assert!(buffer[(all, chips)].modifier.contains(Modifier::REVERSED));
}

/// The loaded fixture with the reader open on a skill folder in a scratch
/// home, waited for so the file is drawn.
fn reader_app(home: &std::path::Path, folder: &std::path::Path, name: &str) -> App {
    let mut app = loaded();
    let mut reader = crate::skill_reader::Reader::open_at(name, folder, Some(home));
    reader.wait();
    app.reader = Some(reader);
    app
}

#[test]
fn reader_styles_markdown_and_masks_secrets() {
    let home = crate::skill_reader::tests::scratch("ui-markdown");
    let folder = crate::skill_reader::tests::demo_skill(&home);
    let app = reader_app(&home, &folder, "demo");
    let wide = render(&app, WIDE);
    assert_snapshot("reader_markdown_160x45", &wide);
    let narrow = render(&app, NARROW);
    assert_snapshot("reader_markdown_80x24", &narrow);
    let text = screen(&wide);
    assert!(text.contains("◆ demo  ›  SKILL.md"), "{text}");
    assert!(text.contains("Markdown · "), "{text}");
    assert!(
        text.contains("● deploy"),
        "the list stays beside it: {text}"
    );
    // Files column: SKILL.md first, folders, the script.
    for file in ["SKILL.md", "assets/", "logo.png", "scripts/", "deploy.py"] {
        assert!(text.contains(file), "{file}: {text}");
    }
    // Headings lose their #s, bullets become •, code gets a gutter.
    assert!(text.contains("Demo") && !text.contains("# Demo"), "{text}");
    assert!(text.contains("• Build the app"), "{text}");
    assert!(text.contains("╭─ python"), "{text}");
    assert!(text.contains("│ print(\"ready\")"), "{text}");
    assert!(!text.contains("sk-ant-api03"), "the secret is masked");
    assert!(text.contains("API_KEY=****"), "{text}");
    assert!(text.contains("1 secret masked"), "{text}");
    // The heading is styled from the core's token classes.
    let y = row_of(&wide, "Demo");
    let x = (0..wide.area.width)
        .find(|x| wide[(*x, y)].symbol() == "D" && wide[(*x + 1, y)].symbol() == "e")
        .expect("heading");
    assert!(wide[(x, y)].modifier.contains(Modifier::BOLD));
    // Narrow: full width, a picker instead of the column.
    let text = screen(&narrow);
    assert!(
        !text.contains("● deploy"),
        "the reader takes the width: {text}"
    );
    assert!(text.contains("File 1 of 3"), "{text}");
    assert!(text.contains("f files"), "{text}");
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn reader_highlights_code_and_steps_between_files() {
    let home = crate::skill_reader::tests::scratch("ui-code");
    let folder = crate::skill_reader::tests::demo_skill(&home);
    let mut app = reader_app(&home, &folder, "demo");
    let reader = app.reader.as_mut().expect("reader");
    reader.step_file(-1);
    reader.wait();
    assert_eq!(reader.current_path(), Some("scripts/deploy.py"));
    let wide = render(&app, WIDE);
    assert_snapshot("reader_code_160x45", &wide);
    let narrow = render(&app, NARROW);
    assert_snapshot("reader_code_80x24", &narrow);
    let text = screen(&wide);
    assert!(text.contains("Python · 12 lines"), "{text}");
    assert!(
        text.contains(" 1  #!/usr/bin/env python3"),
        "line numbers: {text}"
    );
    // `def` is a keyword: a different colour from plain text.
    let y = row_of(&wide, "def main");
    let x = (0..wide.area.width)
        .find(|x| wide[(*x, y)].symbol() == "d" && wide[(*x + 1, y)].symbol() == "e")
        .expect("def");
    let m = (x..wide.area.width)
        .find(|x| wide[(*x, y)].symbol() == "m")
        .expect("main");
    assert_ne!(
        wide[(x, y)].fg,
        wide[(m, y)].fg,
        "keyword and function differ"
    );
    assert!(
        plain(&footer_line(&app, Palette::ansi(), 156)).contains("[ ] file"),
        "the footer names the file keys"
    );

    // The image: what it is, and the Open key.
    let reader = app.reader.as_mut().expect("reader");
    reader.step_file(-1);
    reader.wait();
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("PNG image"), "{text}");
    assert!(text.contains("3 × 2 px"), "{text}");
    assert!(text.contains("e open in the default app"), "{text}");

    // The narrow picker lists every file and opens the chosen one.
    let reader = app.reader.as_mut().expect("reader");
    reader.open_picker();
    reader.move_picker(1);
    let text = screen(&render(&app, NARROW));
    assert!(
        text.contains("FILES") && text.contains("› scripts/deploy.py"),
        "{text}"
    );
    let reader = app.reader.as_mut().expect("reader");
    reader.confirm_picker();
    reader.wait();
    assert_eq!(reader.current_path(), Some("scripts/deploy.py"));
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn reader_shows_an_invalid_skill() {
    let home = crate::skill_reader::tests::scratch("ui-invalid");
    let folder = home.join("skills/broken");
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join("README.md"), "# not a skill\n").expect("readme");
    let app = reader_app(&home, &folder, "broken");
    let wide = render(&app, WIDE);
    assert_snapshot("reader_invalid_160x45", &wide);
    let narrow = render(&app, NARROW);
    assert_snapshot("reader_invalid_80x24", &narrow);
    for text in [screen(&wide), screen(&narrow)] {
        assert!(text.contains("Invalid skill: no SKILL.md"), "{text}");
        assert!(text.contains("~/skills/broken has no SKILL.md"), "{text}");
        assert!(!text.contains(&home.display().to_string()), "paths use ~");
    }
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn a_truncated_file_says_so() {
    let home = crate::skill_reader::tests::scratch("ui-large");
    let folder = crate::skill_reader::tests::demo_skill(&home);
    let line = "Lorem ipsum dolor sit amet, consectetur adipiscing elit.\n";
    let big = line.repeat(inventory_core::reader::MAX_TEXT_BYTES as usize / line.len() + 50);
    std::fs::write(folder.join("notes.txt"), big).expect("big file");
    let mut app = reader_app(&home, &folder, "demo");
    let reader = app.reader.as_mut().expect("reader");
    let index = reader
        .files
        .iter()
        .position(|&i| reader.entries[i].path == "notes.txt")
        .expect("notes.txt");
    reader.select_file(index);
    reader.wait();
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("⚠ Showing the first 512.0 KB of"), "{text}");
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn new_surfaces_draw_in_every_palette() {
    let home = crate::skill_reader::tests::scratch("ui-palettes");
    let folder = crate::skill_reader::tests::demo_skill(&home);
    for palette in [
        themed(),
        themed().with_rounded(true),
        Palette::ansi(),
        Palette::plain(),
    ] {
        let mut app = reader_app(&home, &folder, "demo");
        app.palette = palette;
        for size in [WIDE, NARROW, (110, 30), (60, 16)] {
            render(&app, size);
        }
        app.reader = None;
        app.refresh();
        render(&app, WIDE);
        let mut app = plugin_app();
        app.palette = palette;
        app.enter_contents();
        for size in [WIDE, NARROW, (60, 16)] {
            render(&app, size);
        }
    }
    let _ = std::fs::remove_dir_all(home);
}
