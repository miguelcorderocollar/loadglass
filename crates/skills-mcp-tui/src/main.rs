mod app;
mod args;
mod dedupe;
mod effective;
#[cfg(test)]
mod fixture;
mod forms;
mod logos;
mod manage;
mod menu;
mod model;
mod runner;
mod skill_reader;
mod theme;
mod ui;
mod updates;
mod version;

use app::App;
use args::Args;
use clap::Parser;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyModifiers,
    MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use model::{Facet, Page};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::error::Error;
use std::io;
use std::time::Duration;

/// The terminal, with Sixel logos written by [`logos::LogoBackend`].
type Term = Terminal<logos::LogoBackend<CrosstermBackend<io::Stdout>>>;

fn main() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();
    install_panic_hook();
    let mut terminal = setup_terminal()?;
    let result = run_app(&mut terminal, args);
    let _ = logos::Logos::delete(terminal.backend_mut());
    restore_terminal(&mut terminal)?;
    result.map_err(Into::into)
}

/// Puts the terminal back (raw mode, mouse, alternate screen, cursor)
/// before a panic message is printed.
fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let mut stdout = io::stdout();
        let _ = logos::Logos::delete(&mut stdout);
        let _ = disable_raw_mode();
        let _ = execute!(
            stdout,
            DisableMouseCapture,
            LeaveAlternateScreen,
            crossterm::cursor::Show
        );
        default(info);
    }));
}

fn setup_terminal() -> io::Result<Term> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    Terminal::new(logos::LogoBackend::new(CrosstermBackend::new(stdout)))
}

fn restore_terminal(terminal: &mut Term) -> io::Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen
    )?;
    terminal.show_cursor()
}

/// Sets up client logos in `mode` (see [`logos::choose`]) and sends the
/// terminal what it needs. Images need a truecolor palette and a known cell
/// size; without them logos fall back to `text`. `NO_COLOR` and the ANSI
/// palette always get badges.
fn setup_logos(
    terminal: &mut Term,
    app: &mut App,
    mode: logos::Mode,
    text: logos::Mode,
) -> io::Result<()> {
    app.logos = None;
    terminal.backend_mut().set_sixels(None);
    if !app.palette.filled() {
        return Ok(());
    }
    let cell = logos::cell_size().filter(|_| mode.images());
    let mode = match (mode, cell) {
        (_, Some(_)) => mode,
        // An image mode without a known cell size.
        _ if mode.images() => text,
        _ => mode,
    };
    let logos = match (mode, cell) {
        (logos::Mode::Kitty | logos::Mode::Sixel, Some(cell)) => {
            logos::Logos::new(mode, cell, app.palette.base_bg)
        }
        (logos::Mode::Glyphs, _) => logos::Logos::glyphs(),
        _ => return Ok(()),
    };
    logos.upload(terminal.backend_mut())?;
    terminal.backend_mut().set_sixels(logos.sixels());
    app.logos = Some(logos);
    Ok(())
}

/// `loadglass` when it is on `PATH`, else the pre-rename
/// `skills-mcp-visualizer` when only that is installed (ADR-020 keeps the old
/// name for one release), else `loadglass`.
fn default_cli() -> String {
    const NAMES: [&str; 2] = ["loadglass", "skills-mcp-visualizer"];
    let dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    NAMES
        .into_iter()
        .find(|name| dirs.iter().any(|dir| dir.join(name).is_file()))
        .unwrap_or(NAMES[0])
        .to_owned()
}

fn run_app(terminal: &mut Term, args: Args) -> io::Result<()> {
    let launch = args.launch();
    let theme = args.theme.unwrap_or_else(|| {
        std::env::var("SMV_TUI_THEME")
            .ok()
            .and_then(|value| theme::ThemeChoice::parse(&value))
            .unwrap_or_default()
    });
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    let mut app = App::with_launch(args.cli.unwrap_or_else(default_cli), args.input, launch);
    let rounded = logos::candidate_terminal();
    app.palette = theme::Palette::detect(no_color, theme).with_rounded(rounded);
    app.utc_offset = local_utc_offset();
    let omarchy = logos::on_omarchy();
    let logo_mode = if app.palette.filled() {
        logos::choose(logos::setting(), logos::multiplexed(), omarchy, || {
            logos::query_graphics(Duration::from_millis(500))
        })
    } else {
        logos::Mode::Badges
    };
    let text_mode = logos::text_mode(omarchy);
    setup_logos(terminal, &mut app, logo_mode, text_mode)?;
    let mut watcher = theme::ThemeWatcher::new(no_color, theme);
    while !app.should_quit {
        app.poll_events();
        terminal.draw(|frame| ui::draw(frame, &app))?;
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) => handle_key(&mut app, key),
                Event::Mouse(mouse) => {
                    let split = terminal.size()?.width >= ui::SPLIT_WIDTH;
                    handle_mouse(&mut app, mouse, split);
                }
                Event::Resize(..) => {
                    // A font zoom changes the cell size the logos were drawn at.
                    let cell = logos::cell_size();
                    if app
                        .logos
                        .as_ref()
                        .is_some_and(|l| l.mode().images() && Some(l.cell()) != cell)
                    {
                        setup_logos(terminal, &mut app, logo_mode, text_mode)?;
                    }
                }
                _ => {}
            }
        }
        if let Some(request) = app.pending_manage.take() {
            run_manage(terminal, &mut app, &request)?;
            setup_logos(terminal, &mut app, logo_mode, text_mode)?;
        }
        if let Some(palette) = watcher.poll() {
            app.palette = palette.with_rounded(rounded);
            setup_logos(terminal, &mut app, logo_mode, text_mode)?;
            terminal.clear()?;
        }
        app.tick();
    }
    Ok(())
}

/// Clicks select rows, tabs, client chips, and buttons; the wheel moves the
/// selection (or scrolls the full-screen inspector). Open overlays keep
/// their keys: a click outside help or the views menu closes it.
fn handle_mouse(app: &mut App, mouse: MouseEvent, split: bool) {
    use ui::Hit;
    let target = ui::hit_at(app, mouse.column, mouse.row);
    match mouse.kind {
        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
            if app.form.is_some()
                || app.picker.is_some()
                || app.menu.is_some()
                || app.help_open
                || app.views_open
            {
                return;
            }
            let delta = if mouse.kind == MouseEventKind::ScrollUp {
                -1
            } else {
                1
            };
            if let Some(reader) = app
                .reader
                .as_mut()
                .filter(|_| matches!(target, Some(Hit::Reader | Hit::ReaderFile(_))))
            {
                reader.scroll_by(delta * 3);
            } else if (app.detail_open && !split) || app.contents.is_some_and(|c| c.entry_open) {
                app.scroll_detail(delta * 2);
            } else if matches!(target, Some(Hit::List | Hit::Row(_))) {
                app.move_selection(delta);
            }
        }
        MouseEventKind::Down(MouseButton::Left) => {
            if app.form.is_some() || app.picker.is_some() {
                return;
            }
            if app.menu.is_some() {
                if target != Some(Hit::Overlay) {
                    app.menu = None;
                }
                return;
            }
            if app.help_open || app.views_open {
                if target != Some(Hit::Overlay) {
                    app.help_open = false;
                    app.views_open = false;
                }
                return;
            }
            if app.search_mode && target != Some(Hit::Search) {
                app.commit_search();
            }
            match target {
                Some(Hit::Row(index)) => {
                    // A second click on the selection opens the inspector
                    // on narrow terminals. Another record closes the
                    // reader, which showed the previous one.
                    if !split && index == app.selected {
                        app.toggle_detail();
                    } else {
                        if index != app.selected {
                            app.reader = None;
                        }
                        app.select_row(index);
                    }
                }
                Some(Hit::Content(index)) => app.open_contents_entry(Some(index)),
                Some(Hit::ReaderFile(index)) => {
                    if let Some(reader) = app.reader.as_mut() {
                        reader.picker = None;
                        reader.select_entry(index);
                    }
                }
                Some(Hit::Kind(page)) => {
                    app.detail_open = false;
                    app.reader = None;
                    app.set_page(page);
                }
                Some(Hit::Owner(owner)) => app.set_owner(owner),
                Some(Hit::Client(client)) => app.set_client_filter(client),
                Some(Hit::ClearFacets) => app.clear_filters(),
                Some(Hit::Search) if !app.search_mode => app.begin_search(),
                Some(Hit::Add) => app.open_form(if app.page == Page::Mcps {
                    forms::FormKind::AddMcp
                } else {
                    forms::FormKind::InstallSkill
                }),
                Some(Hit::Rescan) => app.refresh(),
                _ => {}
            }
        }
        _ => {}
    }
}

/// Leaves the alternate screen, runs the manage plan in the normal terminal,
/// then restores the TUI and rescans.
fn run_manage(
    terminal: &mut Term,
    app: &mut App,
    request: &manage::ManageRequest,
) -> io::Result<()> {
    if let Some(logos) = &app.logos {
        logos.suspend(terminal.backend_mut())?;
    }
    restore_terminal(terminal)?;
    let outcome = manage::run_in_terminal(app.cli(), request);
    enable_raw_mode()?;
    execute!(terminal.backend_mut(), EnterAlternateScreen)?;
    terminal.clear()?;
    app.manage_outcome = Some(outcome.clone());
    // An update drops the skill from the CLI's cached check.
    app.reload_updates();
    app.refresh();
    app.message = Some(outcome);
    Ok(())
}

/// Local UTC offset in minutes from `date +%z` (std has no time zone
/// support); `None` shows scan times in UTC.
fn local_utc_offset() -> Option<i32> {
    let output = std::process::Command::new("date")
        .arg("+%z")
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    if text.len() != 5 {
        return None;
    }
    let sign = match &text[..1] {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let hours: i32 = text[1..3].parse().ok()?;
    let minutes: i32 = text[3..5].parse().ok()?;
    Some(sign * (hours * 60 + minutes))
}

/// Whether the terminal is wide enough for the list and the inspector
/// side by side.
fn split_now() -> bool {
    crossterm::terminal::size().is_ok_and(|(width, _)| width >= ui::SPLIT_WIDTH)
}

fn handle_key(app: &mut App, key: KeyEvent) {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.quit();
        return;
    }
    if app.search_mode {
        match key.code {
            KeyCode::Esc => app.cancel_search(),
            KeyCode::Enter => app.commit_search(),
            KeyCode::Backspace => app.pop_search_char(),
            KeyCode::Char(value) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                app.push_search_char(value)
            }
            _ => {}
        }
        return;
    }
    if app.form.is_some() {
        handle_form_key(app, key);
        return;
    }
    if app.picker.is_some() {
        handle_picker_key(app, key);
        return;
    }
    if app.menu.is_some() {
        handle_menu_key(app, key);
        return;
    }
    if app.help_open {
        match key.code {
            KeyCode::Char('q') | KeyCode::Char('Q') => app.quit(),
            _ => app.toggle_help(),
        }
        return;
    }
    if app.views_open {
        match key.code {
            KeyCode::Char('k') => {
                app.views_open = false;
                app.set_page(Page::Skills);
            }
            KeyCode::Char(value) => {
                if let Some(page) = Page::from_view_key(value) {
                    app.views_open = false;
                    app.set_page(page);
                } else if value == 'g' {
                    app.views_open = false;
                }
            }
            KeyCode::Esc => app.views_open = false,
            _ => {}
        }
        return;
    }

    if app.reader.is_some() {
        handle_reader_key(app, key);
        return;
    }

    if let KeyCode::Char(value) = key.code {
        if let Some(page) = Page::from_key(value) {
            app.detail_open = false;
            app.set_page(page);
            return;
        }
    }

    match key.code {
        KeyCode::Char('q') | KeyCode::Char('Q') => app.quit(),
        KeyCode::Char('?') => app.toggle_help(),
        KeyCode::Char('p') => app.jump_to_plugin(),
        KeyCode::Char('g') => app.toggle_views(),
        KeyCode::Char('.') => app.open_menu(),
        KeyCode::Esc => app.escape(),
        KeyCode::Char(' ') => app.open_reader(),
        KeyCode::Char('/') => app.begin_search(),
        KeyCode::Char('r') | KeyCode::Char('R') => app.refresh(),
        // Plugins page: Enter or → moves into the plugin's contents (on a
        // narrow terminal, once its details are open); Enter there opens
        // an entry in the inspector's place.
        KeyCode::Enter | KeyCode::Right if app.contents.is_some_and(|c| !c.entry_open) => {
            app.open_contents_entry(None)
        }
        KeyCode::Up | KeyCode::Char('k') if app.contents.is_some_and(|c| !c.entry_open) => {
            app.move_contents(-1)
        }
        KeyCode::Down | KeyCode::Char('j') if app.contents.is_some_and(|c| !c.entry_open) => {
            app.move_contents(1)
        }
        KeyCode::Left if app.contents.is_some() => app.escape(),
        KeyCode::Up | KeyCode::Char('k') if app.contents.is_some() => app.scroll_detail(-1),
        KeyCode::Down | KeyCode::Char('j') if app.contents.is_some() => app.scroll_detail(1),
        KeyCode::Enter | KeyCode::Right
            if app.selected_has_contents() && (split_now() || app.detail_open) =>
        {
            app.enter_contents()
        }
        KeyCode::Enter => app.toggle_detail(),
        KeyCode::Char('y') => app.copy_selected_path(),
        KeyCode::Char('u') => app.request_manage(manage::ManageAction::Update),
        KeyCode::Char('D') => app.request_manage(manage::ManageAction::Remove),
        KeyCode::Char('L') => app.open_link_picker(),
        KeyCode::Char('U') => app.open_unlink(),
        // Plugins: the agent's own on/off; skills and MCP: per agent.
        KeyCode::Char('T') if app.selected_is_plugin() => app.request_plugin_toggle(),
        KeyCode::Char('T') => app.open_toggle(),
        KeyCode::Char('S') => app.request_dedupe(),
        KeyCode::Char('a') => app.open_form(forms::FormKind::InstallSkill),
        KeyCode::Char('M') => app.open_form(forms::FormKind::AddMcp),
        KeyCode::Char('K') => app.start_update_check(),
        KeyCode::Char('A') => app.request_global(manage::update_all_request()),
        KeyCode::Char('e') => app.open_selected_path(),
        KeyCode::Char('c') => app.cycle_facet(Facet::Client),
        KeyCode::Char('s') => app.cycle_facet(Facet::Scope),
        KeyCode::Char('o') | KeyCode::Char('i') => app.cycle_owner(1),
        KeyCode::Char('I') => app.cycle_owner(-1),
        KeyCode::Char('f') => app.cycle_kind(),
        KeyCode::Char('O') => app.cycle_facet(Facet::Origin),
        KeyCode::Char('v') => app.cycle_facet(Facet::Status),
        KeyCode::Char('t') => app.cycle_facet(Facet::Transport),
        KeyCode::Char('C') => app.clear_search(),
        KeyCode::Char('x') | KeyCode::Char('X') => app.clear_filters(),
        KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
            app.detail_open = false;
            app.next_page(1);
        }
        KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
            app.detail_open = false;
            app.next_page(-1);
        }
        KeyCode::Up | KeyCode::Char('k') if app.detail_open => app.scroll_detail(-1),
        KeyCode::Down | KeyCode::Char('j') if app.detail_open => app.scroll_detail(1),
        KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
        KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
        KeyCode::PageUp => app.move_selection(-10),
        KeyCode::PageDown => app.move_selection(10),
        KeyCode::Home => app.move_to_start(),
        KeyCode::End | KeyCode::Char('G') => app.move_to_end(),
        _ => {}
    }
}

/// Reader keys: ↑↓ scroll, `[` `]` the previous and next file, `f` the
/// file picker, `e` opens the file, Esc or Space closes.
fn handle_reader_key(app: &mut App, key: KeyEvent) {
    let Some(reader) = app.reader.as_mut() else {
        return;
    };
    if reader.picker.is_some() {
        match key.code {
            KeyCode::Esc | KeyCode::Char('f') => reader.picker = None,
            KeyCode::Up | KeyCode::Char('k') => reader.move_picker(-1),
            KeyCode::Down | KeyCode::Char('j') => reader.move_picker(1),
            KeyCode::Enter => reader.confirm_picker(),
            _ => {}
        }
        return;
    }
    match key.code {
        KeyCode::Esc | KeyCode::Char(' ') => app.reader = None,
        KeyCode::Char('q') | KeyCode::Char('Q') => app.quit(),
        KeyCode::Char('?') => app.toggle_help(),
        KeyCode::Up | KeyCode::Char('k') => reader.scroll_by(-1),
        KeyCode::Down | KeyCode::Char('j') => reader.scroll_by(1),
        KeyCode::PageUp => reader.scroll_by(-10),
        KeyCode::PageDown => reader.scroll_by(10),
        KeyCode::Home | KeyCode::Char('g') => reader.scroll = 0,
        KeyCode::End | KeyCode::Char('G') => reader.scroll_to_end(),
        KeyCode::Char('[') => reader.step_file(-1),
        KeyCode::Char(']') => reader.step_file(1),
        KeyCode::Char('f') => reader.open_picker(),
        KeyCode::Char('e') => app.open_reader_file(),
        KeyCode::Char('r') | KeyCode::Char('R') => app.refresh(),
        _ => {}
    }
}

/// Form keys: Tab / ↑↓ move between fields and clients, typing edits the
/// focused field, Space toggles a client, `a` toggles all clients, Enter
/// submits, Esc cancels.
fn handle_form_key(app: &mut App, key: KeyEvent) {
    let Some(form) = app.form.as_mut() else {
        return;
    };
    match key.code {
        KeyCode::Esc => app.form = None,
        KeyCode::Enter => app.submit_form(),
        KeyCode::Tab | KeyCode::Down => form.focus_by(1),
        KeyCode::BackTab | KeyCode::Up => form.focus_by(-1),
        KeyCode::Backspace => form.backspace(),
        KeyCode::Char(value) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            form.type_char(value)
        }
        _ => {}
    }
}

/// Menu keys: ↑↓ choose, Enter runs, an item's own key runs it directly,
/// Esc (or `.` again) closes; in the "How to…" text, any key goes back.
fn handle_menu_key(app: &mut App, key: KeyEvent) {
    let Some(menu) = app.menu.as_mut() else {
        return;
    };
    if let Some(info) = &menu.info {
        match key.code {
            KeyCode::Char('q') => app.menu = None,
            KeyCode::Char('y') => {
                let text = info.text.clone();
                app.copy_text(&text, "instruction copied to clipboard");
            }
            _ => menu.info = None,
        }
        return;
    }
    let chosen = match key.code {
        KeyCode::Esc | KeyCode::Char('.') | KeyCode::Char('q') => {
            app.menu = None;
            None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            menu.move_by(-1);
            None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            menu.move_by(1);
            None
        }
        KeyCode::Enter => app.choose_menu(None),
        KeyCode::Char(value) => app.choose_menu(Some(value)),
        _ => None,
    };
    if let Some(value) = chosen {
        handle_key(app, KeyEvent::new(KeyCode::Char(value), KeyModifiers::NONE));
    }
}

fn handle_picker_key(app: &mut App, key: KeyEvent) {
    let Some(picker) = app.picker.as_mut() else {
        return;
    };
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => app.picker = None,
        KeyCode::Enter => app.confirm_picker(),
        KeyCode::Up | KeyCode::Char('k') => picker.move_by(-1),
        KeyCode::Down | KeyCode::Char('j') => picker.move_by(1),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_and_search_keys_drive_the_app_state() {
        let mut app = App::new("definitely-not-installed-skills-cli".into(), None);

        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE),
        );
        assert_eq!(app.page, Page::Mcps);

        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE),
        );
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE),
        );
        assert!(app.search_mode);
        assert_eq!(app.search_input, "h");

        handle_key(&mut app, KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.search_mode);
        assert!(app.search.is_empty());
    }

    #[test]
    fn owner_and_kind_keys_match_the_plugin() {
        let mut app = App::new("definitely-not-installed-skills-cli".into(), None);
        assert_eq!(app.page, Page::Skills);
        assert_eq!(app.owner, model::Owner::Mine);
        app.apply_test_result(runner::ScanResult {
            snapshot: Some(fixture::snapshot("complete")),
            warning: None,
            error: None,
        });
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE),
        );
        assert_eq!(
            app.owner,
            model::Owner::Harness,
            "empty Plugins tab is skipped"
        );
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('I'), KeyModifiers::SHIFT),
        );
        assert_eq!(app.owner, model::Owner::Mine);
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE),
        );
        assert_eq!(app.page, Page::Mcps);
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('O'), KeyModifiers::SHIFT),
        );
        assert_eq!(app.owner, model::Owner::Mine, "O cycles origin, not owner");
    }

    #[test]
    fn overlays_and_views_menu_capture_keys() {
        let mut app = App::new("definitely-not-installed-skills-cli".into(), None);
        let press =
            |app: &mut App, code: KeyCode| handle_key(app, KeyEvent::new(code, KeyModifiers::NONE));
        press(&mut app, KeyCode::Char('?'));
        assert!(app.help_open);
        press(&mut app, KeyCode::Char('j'));
        assert!(!app.help_open, "any key closes help");
        press(&mut app, KeyCode::Char('g'));
        assert!(app.views_open);
        press(&mut app, KeyCode::Char('s'));
        assert_eq!(app.page, Page::Sources);
        assert!(!app.views_open);
        press(&mut app, KeyCode::Right);
        assert_eq!(app.page, Page::Skills, "arrows return to the kind tabs");
    }

    #[test]
    fn dot_opens_the_actions_menu_and_its_keys_run_the_action() {
        let mut app = App::new("definitely-not-installed-skills-cli".into(), None);
        app.apply_test_result(runner::ScanResult {
            snapshot: Some(fixture::snapshot("complete")),
            warning: None,
            error: None,
        });
        let press =
            |app: &mut App, code: KeyCode| handle_key(app, KeyEvent::new(code, KeyModifiers::NONE));
        app.set_owner(model::Owner::All);
        press(&mut app, KeyCode::Char('.'));
        let menu = app.menu.as_ref().expect("menu");
        assert_eq!(menu.title, "deploy");
        // Keys the menu does not list do nothing while it is open.
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(app.page, Page::Skills);
        assert!(app.menu.is_some());
        press(&mut app, KeyCode::Esc);
        assert!(app.menu.is_none(), "Esc closes");

        // A "How to…" item shows its text; any key goes back to the list.
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(
            app.selected_row().map(|r| r.name.as_str()),
            Some("imagegen")
        );
        press(&mut app, KeyCode::Char('.'));
        let index = app
            .menu
            .as_ref()
            .and_then(|m| m.items.iter().position(|i| i.key().is_none()))
            .expect("how-to item");
        for _ in 0..index {
            press(&mut app, KeyCode::Down);
        }
        press(&mut app, KeyCode::Enter);
        let info = app
            .menu
            .as_ref()
            .and_then(|m| m.info.clone())
            .expect("info");
        assert!(info.text.contains("[[skills.config]]"), "{info:?}");
        assert!(
            info.file
                .as_deref()
                .is_some_and(|file| file.ends_with(".codex/config.toml")),
            "{info:?}"
        );
        press(&mut app, KeyCode::Char('x'));
        let menu = app.menu.as_ref().expect("back to the list");
        assert!(menu.info.is_none());
        assert_eq!(app.filters, model::Filters::default(), "x did not leak");
        press(&mut app, KeyCode::Esc);

        // An item's own key runs it, after the menu closes: `p` on a
        // plugin's MCP server jumps to the plugin.
        app.set_page(Page::Mcps);
        press(&mut app, KeyCode::Char('.'));
        assert!(app.menu.as_ref().is_some_and(|m| m.by_key('p').is_some()));
        press(&mut app, KeyCode::Char('p'));
        assert!(app.menu.is_none());
        assert_eq!(app.page, Page::Plugins);
    }

    #[test]
    fn manage_keys_open_overlays_that_capture_input() {
        let mut app = App::new("definitely-not-installed-skills-cli".into(), None);
        app.apply_test_result(runner::ScanResult {
            snapshot: Some(fixture::snapshot("complete")),
            warning: None,
            error: None,
        });
        let press =
            |app: &mut App, code: KeyCode| handle_key(app, KeyEvent::new(code, KeyModifiers::NONE));
        press(&mut app, KeyCode::Char('M'));
        assert_eq!(
            app.form.as_ref().map(|form| form.kind),
            Some(forms::FormKind::AddMcp)
        );
        for c in "q2/".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        assert!(!app.should_quit, "typing in the form does not quit");
        assert_eq!(app.page, Page::Skills, "typing does not switch pages");
        assert_eq!(app.form.as_ref().expect("form").fields[0].value, "q2/");
        press(&mut app, KeyCode::Enter);
        assert!(app.form.as_ref().expect("form").error.is_some());
        press(&mut app, KeyCode::Esc);
        assert!(app.form.is_none() && app.pending_manage.is_none());

        press(&mut app, KeyCode::Char('a'));
        assert_eq!(
            app.form.as_ref().map(|form| form.kind),
            Some(forms::FormKind::InstallSkill)
        );
        press(&mut app, KeyCode::Esc);

        press(&mut app, KeyCode::Char('A'));
        assert_eq!(
            app.pending_manage.take().map(|request| request.args),
            Some(vec!["skills".into(), "update".into(), "--global".into()])
        );
        // `K` checks in the background, never through the manage screen.
        press(&mut app, KeyCode::Char('K'));
        assert!(app.pending_manage.is_none());
        assert!(app.update_check.is_some());
    }

    fn click(app: &mut App, x: u16, y: u16, split: bool) {
        handle_mouse(
            app,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: x,
                row: y,
                modifiers: KeyModifiers::NONE,
            },
            split,
        );
    }

    fn wheel(app: &mut App, kind: MouseEventKind, x: u16, y: u16) {
        handle_mouse(
            app,
            MouseEvent {
                kind,
                column: x,
                row: y,
                modifiers: KeyModifiers::NONE,
            },
            true,
        );
    }

    /// Draws a frame so the hit map is filled, then finds `needle`.
    fn locate(app: &App, needle: &str) -> (u16, u16) {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(160, 45)).expect("terminal");
        terminal.draw(|frame| ui::draw(frame, app)).expect("draw");
        let buffer = terminal.backend().buffer();
        for y in 0..buffer.area.height {
            let line = (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>();
            if let Some(at) = line.find(needle) {
                return (line[..at].chars().count() as u16, y);
            }
        }
        panic!("{needle} not on screen");
    }

    fn loaded_app() -> App {
        let mut app = App::with_launch(
            "definitely-not-installed-skills-cli".into(),
            None,
            args::Launch {
                owner: model::Owner::All,
                ..args::Launch::default()
            },
        );
        app.apply_test_result(runner::ScanResult {
            snapshot: Some(fixture::snapshot("complete")),
            warning: None,
            error: None,
        });
        app
    }

    #[test]
    fn mouse_clicks_tabs_chips_rows_and_buttons() {
        let mut app = loaded_app();
        let (x, y) = locate(&app, "imagegen");
        click(&mut app, x, y, true);
        assert_eq!(app.selected, 1, "row click selects");

        let (x, y) = locate(&app, "Built-in 1");
        click(&mut app, x, y, true);
        assert_eq!(app.owner, model::Owner::Harness);

        let (x, y) = locate(&app, "All 2");
        click(&mut app, x, y, true);
        let (x, y) = locate(&app, "CX Codex");
        click(&mut app, x, y, true);
        assert_eq!(app.filters.client.as_deref(), Some("codex"));
        let (x, y) = locate(&app, "CX Codex");
        click(&mut app, x, y, true);
        assert_eq!(app.filters.client, None, "a second click clears it");

        let (x, y) = locate(&app, "MCP 1");
        click(&mut app, x, y, true);
        assert_eq!(app.page, Page::Mcps);

        let (x, y) = locate(&app, "+ Add");
        click(&mut app, x, y, true);
        assert_eq!(
            app.form.as_ref().map(|form| form.kind),
            Some(forms::FormKind::AddMcp),
            "Add on the MCP tab adds an MCP server"
        );
        app.form = None;

        let (x, y) = locate(&app, "Search names");
        click(&mut app, x, y, true);
        assert!(app.search_mode);
        let (x, y) = locate(&app, "Skills 2");
        click(&mut app, x, y, true);
        assert!(!app.search_mode, "clicking elsewhere ends the search edit");
        assert_eq!(app.page, Page::Skills);
    }

    #[test]
    fn wheel_moves_the_selection_and_clicks_close_help() {
        let mut app = loaded_app();
        let (x, y) = locate(&app, "● deploy");
        wheel(&mut app, MouseEventKind::ScrollDown, x, y);
        assert_eq!(app.selected, 1);
        wheel(&mut app, MouseEventKind::ScrollUp, x, y);
        assert_eq!(app.selected, 0);
        let (hx, hy) = locate(&app, "Rescan");
        wheel(&mut app, MouseEventKind::ScrollDown, hx, hy);
        assert_eq!(app.selected, 0, "the wheel only scrolls over the list");

        app.toggle_help();
        let (kx, ky) = locate(&app, "Keys");
        click(&mut app, kx, ky, true);
        assert!(app.help_open, "clicks inside help keep it open");
        click(&mut app, 0, 0, true);
        assert!(!app.help_open, "clicks outside close it");
    }

    #[test]
    fn space_opens_the_reader_and_esc_closes_it() {
        let mut app = loaded_app();
        let press =
            |app: &mut App, code: KeyCode| handle_key(app, KeyEvent::new(code, KeyModifiers::NONE));
        press(&mut app, KeyCode::Char(' '));
        let reader = app.reader.as_ref().expect("reader on the deploy skill");
        assert_eq!(reader.name, "deploy");
        // The fixture's folders do not exist: the reader says so.
        assert_eq!(reader.error.as_ref().map(|e| e.code()), Some("not-found"));
        press(&mut app, KeyCode::Char('2'));
        assert_eq!(app.page, Page::Skills, "the reader keeps its keys");
        press(&mut app, KeyCode::Esc);
        assert!(app.reader.is_none());

        // Not a skill: a message, no reader.
        app.set_page(Page::Plugins);
        press(&mut app, KeyCode::Char(' '));
        assert!(app.reader.is_none());
        assert!(
            app.message
                .as_deref()
                .is_some_and(|m| m.contains("opens skills"))
        );
    }

    #[test]
    fn plugin_contents_keys_step_in_and_back_out() {
        let mut app = loaded_app();
        app.set_page(Page::Plugins);
        let press =
            |app: &mut App, code: KeyCode| handle_key(app, KeyEvent::new(code, KeyModifiers::NONE));
        // Narrow (no terminal in tests): Enter opens the plugin's details,
        // → moves into its contents, Enter opens the entry.
        press(&mut app, KeyCode::Enter);
        assert!(app.detail_open);
        press(&mut app, KeyCode::Right);
        assert_eq!(app.contents, Some(app::Contents::default()));
        assert_eq!(app.page, Page::Plugins, "→ did not switch kind");
        press(&mut app, KeyCode::Down);
        assert_eq!(app.contents.map(|c| c.cursor), Some(0), "one entry");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.contents_entry().map(|r| r.kind.as_str()), Some("mcp"));
        assert!(app.contents.is_some_and(|c| c.entry_open));
        press(&mut app, KeyCode::Esc);
        assert!(app.contents.is_some_and(|c| !c.entry_open));
        press(&mut app, KeyCode::Left);
        assert!(app.contents.is_none());
        assert!(app.detail_open, "← leaves the contents, not the details");
        press(&mut app, KeyCode::Esc);
        assert!(!app.detail_open);
    }

    #[test]
    fn second_click_opens_the_inspector_on_narrow_terminals() {
        let mut app = loaded_app();
        let (x, y) = locate(&app, "● deploy");
        click(&mut app, x, y, false);
        assert!(app.detail_open);
        let mut app = loaded_app();
        click(&mut app, x, y, true);
        assert!(!app.detail_open, "the inspector is always open when wide");
    }
}
