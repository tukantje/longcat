use std::{io, time::Duration};
use ratatui::crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture, Event},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};

pub mod app;
pub mod ui;
pub mod api;

use crate::app::App;
use crate::ui::draw;

#[tokio::main]
async fn main() -> Result<(), anyhow::Error> {
    // Setup logging
    let file_appender = tracing_appender::rolling::daily("logs", "tui.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);
    tracing_subscriber::fmt()
        .with_writer(non_blocking)
        .init();

    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // Create app
    let mut app = App::new();
    app.init().await;

    // Run app
    let res = run_app(&mut terminal, &mut app).await;

    // Restore terminal
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    if let Err(err) = res {
        println!("{:?}", err)
    }

    Ok(())
}

async fn run_app<B: ratatui::backend::Backend>(terminal: &mut Terminal<B>, app: &mut App) -> io::Result<()> {
    loop {
        terminal.draw(|f| draw(f, app))?;

        if ratatui::crossterm::event::poll(Duration::from_millis(250))? {
            match ratatui::crossterm::event::read()? {
                Event::Key(key) => {
                    if app.handle_key(key).await {
                        return Ok(());
                    }
                },
                Event::Mouse(mouse) => {
                    app.handle_mouse(mouse).await;
                },
                Event::Resize(w, h) => {
                    app.terminal_size = (w, h);
                },
                _ => {}
            }
        }
        
        if let Some(post_id) = app.pending_navigation.take() {
            app.navigate_to_post(post_id).await;
        }

        if let crate::app::CurrentScreen::Home = app.current_screen {
           // check for exit if needed or just loop
        }
    }
}
