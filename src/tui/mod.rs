mod app;
mod ui;

use anyhow::Result;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind};
use ratatui::crossterm::execute;

use crate::constants::{FRAME, IDLE_FRAME};
use crate::groups::SortBy;
use app::App;

/// Abre a interface até o usuário sair.
pub fn run(sort: SortBy) -> Result<()> {
    let mut app = App::new(sort);
    let mut terminal = ratatui::init();
    let result = execute!(std::io::stdout(), EnableMouseCapture).map_err(Into::into).and_then(|_| event_loop(&mut terminal, &mut app));
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn event_loop(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;
        if app.quit {
            return Ok(());
        }
        let wait = if app.animating() { FRAME } else { IDLE_FRAME };
        if event::poll(wait)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => app.on_key(key),
                Event::Mouse(mouse) => app.on_mouse(mouse),
                _ => {}
            }
        }
        app.refresh();
    }
}
