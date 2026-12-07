//! Rendering tests. Screens are drawn into a `TestBackend` at 160x45 and
//! 80x24 and compared with the text snapshots in `snapshots/`. Run with
//! `UPDATE_SNAPSHOTS=1` to rewrite them after an intended change, then
//! review the diff.

use super::*;
use crate::args::Launch;
use crate::fixture;
use crate::model::Facet;
use crate::runner::ScanResult;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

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
        text.contains("2 active"),
        "the counter counts active records"
    );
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
    assert!(deploy.contains("×2  CL CX"), "{deploy}");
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

#[test]
fn selected_row_uses_one_style_and_spans_keep_only_foregrounds() {
    let app = loaded();
    let buffer = render(&app, WIDE);
    let (x, y) = (0..buffer.area.height)
        .find_map(|y| {
            let line = (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>();
            line.find("› ").map(|x| (x as u16, y))
        })
        .expect("selected row");
    let _ = x;
    for x in 1..80 {
        let cell = &buffer[(x, y)];
        assert_eq!(
            cell.bg,
            Color::Reset,
            "no span backgrounds on the selected row"
        );
        assert_eq!(
            cell.fg,
            Color::Reset,
            "one plain reversed bar, no coloured cells"
        );
        assert!(cell.modifier.contains(Modifier::REVERSED));
    }
    // Other rows have no background at all.
    let other = (y + 2..buffer.area.height)
        .find(|row| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, *row)].symbol())
                .collect::<String>()
                .contains("imagegen")
        })
        .expect("another row");
    assert!((2..80).all(|x| buffer[(x, other)].bg == Color::Reset
        && !buffer[(x, other)].modifier.contains(Modifier::REVERSED)));
}

#[test]
fn narrow_inspector_toggles_with_enter() {
    let mut app = loaded();
    app.toggle_detail();
    let narrow = render(&app, NARROW);
    assert_snapshot("detail_80x24", &narrow);
    let text = screen(&narrow);
    assert!(text.contains("Details · Enter back"));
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
        text.contains("Read-only: never runs MCP commands"),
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
    app.progress = "Step: skills · running — ~/.claude/skills".into();
    let wide = render(&app, WIDE);
    assert_snapshot("scanning_160x45", &wide);
    let narrow = render(&app, NARROW);
    assert_snapshot("scanning_80x24", &narrow);
    let text = screen(&narrow);
    assert!(text.contains("⠋ Step: skills · running"), "{text}");
    assert!(text.contains("Scanning your skills, MCP servers, and plugins…"));
    assert!(text.contains("Esc cancel scan"));
    app.tick = 1;
    assert!(
        screen(&render(&app, NARROW)).contains("⠙ Step"),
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
        Palette::new(true),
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
    let wide = plain(&footer_line(&app, Palette::new(true), 160));
    let hints = wide.trim().split("   ").count();
    assert!((6..=8).contains(&hints), "{hints} hints: {wide}");
    assert!(wide.contains("? help"));
    let narrow = plain(&footer_line(&app, Palette::new(true), 80));
    assert!(narrow.chars().count() <= 80, "{narrow}");
    assert!(
        narrow.contains("Enter details") && narrow.contains("? help"),
        "{narrow}"
    );
}

#[test]
fn no_color_uses_modifiers_only() {
    let mut app = loaded();
    app.color = false;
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
        Palette::new(true),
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
        SECRET_WARNING.to_owned(),
        field_text("Client", "Claude Code"),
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
    assert!(text.contains(&field_text(
        "How",
        "Set enabled = false under [[skills.config]] in config.toml"
    )));
    assert!(text.contains(&field_text("Controlled in", "~/.codex/config.toml")));
    assert!(text.contains(&field_text(
        "Copies",
        "2 separate files share this name — their contents differ"
    )));

    let text = detail_text("deploy", Page::Skills);
    assert!(text.contains(&field_text("Installed by", "You")), "{text}");
    assert!(text.contains("LOCATIONS  ·  2 LINKS TO ONE FILE"));
    assert!(text.contains("~/.claude/skills/deploy/SKILL.md  link"));
    assert!(text.contains(&field_text("Client", "Claude Code, Codex")));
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
