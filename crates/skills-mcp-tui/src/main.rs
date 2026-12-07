mod app;
mod args;
mod effective;
#[cfg(test)]
mod fixture;
mod forms;
mod manage;
mod model;
mod runner;
mod theme;
mod ui;

use app::App;
use args::Args;
use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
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

fn main() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();
    let mut terminal = setup_terminal()?;
    let result = run_app(&mut terminal, args);
    restore_terminal(&mut terminal)?;
    result.map_err(Into::into)
}

fn setup_terminal() -> io::Result<Terminal<CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    Terminal::new(CrosstermBackend::new(stdout))
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> io::Result<()> {
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()
}

fn run_app(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, args: Args) -> io::Result<()> {
    let launch = args.launch();
    let theme = args.theme.unwrap_or_else(|| {
        std::env::var("SMV_TUI_THEME")
            .ok()
            .and_then(|value| theme::ThemeChoice::parse(&value))
            .unwrap_or_default()
    });
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    let mut app = App::with_launch(args.cli, args.input, launch);
    app.palette = theme::Palette::detect(no_color, theme);
    app.utc_offset = local_utc_offset();
    while !app.should_quit {
        app.poll_events();
        terminal.draw(|frame| ui::draw(frame, &app))?;
        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                handle_key(&mut app, key);
            }
        }
        if let Some(request) = app.pending_manage.take() {
            run_manage(terminal, &mut app, &request)?;
        }
        app.tick();
    }
    Ok(())
}

/// Leaves the alternate screen, runs the manage plan in the normal terminal,
/// then restores the TUI and rescans.
fn run_manage(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    request: &manage::ManageRequest,
) -> io::Result<()> {
    restore_terminal(terminal)?;
    let outcome = manage::run_in_terminal(app.cli(), request);
    enable_raw_mode()?;
    execute!(terminal.backend_mut(), EnterAlternateScreen)?;
    terminal.clear()?;
    app.manage_outcome = Some(outcome.clone());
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
        KeyCode::Esc => app.escape(),
        KeyCode::Char('/') => app.begin_search(),
        KeyCode::Char('r') | KeyCode::Char('R') => app.refresh(),
        KeyCode::Enter => app.toggle_detail(),
        KeyCode::Char('y') => app.copy_selected_path(),
        KeyCode::Char('u') => app.request_manage(manage::ManageAction::Update),
        KeyCode::Char('D') => app.request_manage(manage::ManageAction::Remove),
        KeyCode::Char('L') => app.open_link_picker(),
        KeyCode::Char('U') => app.open_unlink(),
        KeyCode::Char('a') => app.open_form(forms::FormKind::InstallSkill),
        KeyCode::Char('M') => app.open_form(forms::FormKind::AddMcp),
        KeyCode::Char('K') => app.request_global(manage::check_request()),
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
        press(&mut app, KeyCode::Char('K'));
        assert_eq!(
            app.pending_manage.take().map(|request| request.label),
            Some("check skills for updates".into())
        );
    }
}
