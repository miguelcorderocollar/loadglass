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
    assert!(
        text.contains("Scanned 00:00 UTC · 2 shown · ~42 tokens always loaded"),
        "{text}"
    );
    assert!(text.contains("Skills 2"), "kind tab counts");
    assert!(text.contains("Yours 1"), "owner tab counts");
    assert!(
        !text.contains("2 active"),
        "the active count is left out when everything shown is active"
    );
    assert!(
        !text.contains("EVERYTHING"),
        "group headers already name the owner groups"
    );
    assert!(text.contains("INSTALLED BY YOU"));
    assert!(text.contains("OWNERSHIP"));

    let narrow = render(&app, NARROW);
    assert_snapshot("list_80x24", &narrow);
    assert!(
        !screen(&narrow).contains("OWNERSHIP"),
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
    assert!(deploy.contains("×2   CL   CX"), "{deploy}");
    let imagegen = text
        .lines()
        .find(|line| line.contains("● imagegen"))
        .expect("imagegen row");
    assert!(imagegen.contains("×2 ≠"), "{imagegen}");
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
    assert_eq!(
        buffer[(0, y)].symbol(),
        "▌",
        "accent marker on the left edge"
    );
    assert_eq!(buffer[(0, y)].fg, Color::Cyan);
    for x in 1..80 {
        assert!(
            !buffer[(x, y)].modifier.contains(Modifier::REVERSED),
            "no reversed block"
        );
    }
    let other = row_of(&buffer, "● imagegen");
    assert_eq!(buffer[(0, other)].symbol(), " ");
}

#[test]
fn omarchy_theme_fills_panes_and_paints_a_selection_bar() {
    let mut app = loaded();
    app.palette = themed();
    let buffer = render(&app, WIDE);
    let y = row_of(&buffer, "● deploy");
    let selection = Color::Rgb(0x25, 0x2e, 0x56);
    assert_eq!(buffer[(0, y)].symbol(), "▌");
    assert_eq!(buffer[(0, y)].fg, Color::Rgb(0x7d, 0x82, 0xd9));
    for x in 0..60 {
        let cell = &buffer[(x, y)];
        assert_eq!(cell.bg, selection, "full-width selection bar at x={x}");
        assert!(!cell.modifier.contains(Modifier::REVERSED));
    }
    let other = row_of(&buffer, "● imagegen");
    assert_eq!(buffer[(10, other)].bg, Color::Rgb(0x06, 0x0b, 0x1e));
    // Inspector on lighter_background, header strip on dark_background.
    assert_eq!(buffer[(150, 20)].bg, Color::Rgb(0x13, 0x1a, 0x3a));
    assert_eq!(buffer[(150, 0)].bg, Color::Rgb(0x04, 0x08, 0x16));
    // No box drawing anywhere.
    let text = screen(&buffer);
    for glyph in ["╭", "┌", "─", "│"] {
        assert!(!text.contains(glyph), "found {glyph}:\n{text}");
    }
    // Claude's chip is orange.
    let deploy = (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect::<String>();
    let at = deploy.find(" CL ").expect("chip") as u16;
    let at = deploy[..at as usize].chars().count() as u16;
    assert_eq!(buffer[(at + 1, y)].fg, Color::Rgb(0xeb, 0x8b, 0x54));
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
    assert!(!before.contains("Manage"), "{before}");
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
        after.contains(&field_text("Manage", "u update  ·  D remove")),
        "{after}"
    );
    let ordered = manage_keys(&row, &[("U", "unlink"), ("L", "link to client")])
        .into_iter()
        .map(|(key, _)| key)
        .collect::<Vec<_>>();
    assert_eq!(ordered, ["L", "u", "U", "D"], "safe to destructive");
    assert!(after.contains("Manage"), "{after}");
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
        .any(|(key, _)| *key == "L  u  U  D");
    assert!(help, "help lists the manage keys");
}

#[test]
fn narrow_inspector_toggles_with_enter() {
    let mut app = loaded();
    app.toggle_detail();
    let narrow = render(&app, NARROW);
    assert_snapshot("detail_80x24", &narrow);
    let text = screen(&narrow);
    assert!(text.contains("Enter back to the list"));
    assert!(text.contains("OWNERSHIP"));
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
        assert!(text.contains("⠋ Scanning…"), "spinner in the title line");
        assert!(text.contains("Scanning your skills, MCP servers, and plugins…"));
        assert!(text.contains("Esc cancel scan"));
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
    assert!(text.contains("client Claude Code"), "facet chip: {text}");
    assert!(text.contains("1 loaded by Claude Code"), "{text}");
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
    assert!((6..=9).contains(&hints), "{hints} hints: {wide}");
    assert!(wide.contains("? help"));
    assert!(wide.contains("a add skill"), "{wide}");
    assert!(
        !wide.contains("a manage"),
        "a adds a skill, it does not manage"
    );
    let narrow = plain(&footer_line(&app, Palette::ansi(), 80));
    assert!(narrow.chars().count() <= 80, "{narrow}");
    assert!(
        narrow.contains("Enter details") && narrow.contains("? help"),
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
        "Disabled".to_owned(),
        "OWNERSHIP".to_owned(),
        field_text("Installed by", "The github plugin"),
        field_text("Can disable", "Only by disabling its plugin"),
        field_text("Can remove", "Only by uninstalling its plugin"),
        "CONNECTION".to_owned(),
        field_text("Transport", "http"),
        field_text("Env keys", "GITHUB_TOKEN"),
        "A literal secret is written in this config".to_owned(),
        "⚠ Secret".to_owned(),
        field_text("Read by", "Claude Code"),
        "~/.claude/plugins/github/.mcp.json".to_owned(),
    ] {
        assert!(text.contains(&expected), "missing `{expected}` in:\n{text}");
    }
    assert!(!text.contains("/home/tester"), "home must be shortened");
}

#[test]
fn skill_detail_shows_control_context_copies_and_provenance() {
    let text = detail_text("imagegen", Page::Skills);
    assert!(
        text.contains(&field_text("Installed by", "Codex, built in")),
        "{text}"
    );
    assert!(text.contains(&field_text("Can disable", "Per client")));
    assert!(text.contains(&field_text("Can remove", "No")));
    assert!(
        text.contains("│ Set enabled = false under [[skills.config]] in config.toml"),
        "the How instruction sits in a card: {text}"
    );
    assert!(text.contains(&field_text("Controlled in", "~/.codex/config.toml")));
    assert!(text.contains(&field_text(
        "Copies",
        "2 separate files share this name — their contents differ"
    )));

    let text = detail_text("deploy", Page::Skills);
    assert!(text.contains(&field_text("Installed by", "You")), "{text}");
    assert!(text.contains("LOCATIONS  ·  2 LINKS TO ONE FILE"));
    assert!(text.contains("~/.claude/skills/deploy/SKILL.md  link"));
    assert!(text.contains(&field_text("Read by", "Claude Code, Codex")));
    assert!(!text.contains("Client  "), "one label for readers");
    assert!(text.contains(&field_text(
        "Context",
        "~42 tokens always loaded · ~910 when used"
    )));
    assert!(text.contains(&field_text("Source", "https://github.com/acme/skills")));
    assert!(text.contains(&field_text(
        "Lockfile",
        "~/.agents/.skill-lock.json · matches the lock hash"
    )));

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
    assert_eq!(client_mark("grok-build"), "GR");
    assert_eq!(client_mark("windsurf"), "WI");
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
        keys: app.snapshot_keys(row),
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
    assert!(text.contains("CONTENTS"), "{text}");
    assert!(
        text.contains("1 MCP server, LSP servers, commands. Disabling the plugin"),
        "{text}"
    );
    assert!(
        text.contains("○ MCP server  github"),
        "child listed: {text}"
    );

    select(&mut app, Page::Mcps, "github");
    let text = inspector(&app);
    assert!(
        text.contains(&field_text("Part of", "github  ·  p jumps there")),
        "{text}"
    );
    // Not related by name: the deploy skill has no plugin.
    select(&mut app, Page::Skills, "deploy");
    assert!(!inspector(&app).contains("Part of"));
}

#[test]
fn p_jumps_to_the_plugin_and_the_footer_offers_it_only_then() {
    let mut app = loaded();
    assert!(!plain(&footer_line(&app, Palette::ansi(), 160)).contains("p plugin"));
    app.jump_to_plugin();
    assert_eq!(app.page, Page::Skills, "no plugin, no jump");
    assert_eq!(
        app.message.as_deref(),
        Some("The selected item did not come with a plugin")
    );

    select(&mut app, Page::Mcps, "github");
    app.search = "github".into();
    assert!(plain(&footer_line(&app, Palette::ansi(), 160)).contains("p plugin"));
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
        "[x] Cursor",
        "Enter shows the plan · Esc cancels",
        "Enter show plan",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
    let narrow = render(&app, NARROW);
    assert_snapshot("install_80x24", &narrow);
    assert!(screen(&narrow).contains("[x] Cursor"));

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
    assert!(
        inspector(&app).contains("L link to client"),
        "{}",
        inspector(&app)
    );
    app.open_link_picker();
    let picker = app.picker.as_ref().expect("picker");
    assert_eq!(picker.options, vec!["cursor".to_owned()]);
    let text = screen(&render(&app, WIDE));
    assert!(text.contains("Link deploy to client"), "{text}");
    assert!(
        text.contains("› Cursor") && text.contains("  cursor"),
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
    app.request_global(crate::manage::check_request());
    assert_eq!(
        app.pending_manage.take().map(|request| request.args),
        Some(["skills", "check"].map(String::from).to_vec())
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
        github.contains("disabled  ⚠ secret"),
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
