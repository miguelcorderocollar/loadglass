mod app;
mod args;
#[cfg(test)]
mod fixture;
mod model;
mod runner;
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
    let mut app = App::with_launch(args.cli, args.input, launch);
    while !app.should_quit {
        app.poll_events();
        terminal.draw(|frame| ui::draw(frame, &app))?;
        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                handle_key(&mut app, key);
            }
        }
        app.tick();
    }
    Ok(())
}

fn handle_key(app: &mut App, key: KeyEvent) {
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

    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.quit();
        return;
    }
    if let KeyCode::Char(value) = key.code {
        if let Some(page) = Page::from_key(value) {
            app.set_page(page);
            return;
        }
    }

    match key.code {
        KeyCode::Char('q') | KeyCode::Char('Q') => app.quit(),
        KeyCode::Esc => app.cancel_scan(),
        KeyCode::Char('/') => app.begin_search(),
        KeyCode::Char('r') | KeyCode::Char('R') | KeyCode::Enter => app.refresh(),
        KeyCode::Char('y') => app.copy_selected_path(),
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
        KeyCode::Tab => app.next_page(1),
        KeyCode::BackTab => app.next_page(-1),
        KeyCode::Right | KeyCode::Char('l') => app.next_page(1),
        KeyCode::Left | KeyCode::Char('h') => app.next_page(-1),
        KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
        KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
        KeyCode::PageUp => app.move_selection(-10),
        KeyCode::PageDown => app.move_selection(10),
        KeyCode::Home | KeyCode::Char('g') => app.move_to_start(),
        KeyCode::End | KeyCode::Char('G') => app.move_to_end(),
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
            KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE),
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
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE),
        );
        assert_eq!(app.owner, model::Owner::Plugin);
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
}
