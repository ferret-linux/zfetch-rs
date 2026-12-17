// Config editor entry point and event loop.

use std::io;

use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind};
use crossterm::execute;

use crate::prettyconfig::navigation::App;
use crate::prettyconfig::render::draw;
use crate::visuals::{colorcontrol, renderer};

pub fn run() -> io::Result<()> {
    let config = crate::configloader::load_config();
    colorcontrol::set_colors(config.colors);
    renderer::set_box_styles(config.box_style, config.border_line_style);

    // Detect everything before touching the terminal
    let mut app = App::from_config(&config);
    crate::cache::flush();

    // ratatui::init enters raw mode + the alternate screen and restores them on panic;
    // mouse capture is ours to undo, on panic too
    let mut terminal = ratatui::init();
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        previous_hook(info);
    }));
    let result = execute!(io::stdout(), EnableMouseCapture).and_then(|_| event_loop(&mut terminal, &mut app));

    // Always restore, whether the loop ended normally or with an error
    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();

    if let Some(msg) = &app.status_message {
        println!("{msg}");
    }
    result
}

fn event_loop(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> io::Result<()> {
    while !app.should_exit {
        terminal.draw(|frame| draw(frame, app))?;
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => app.handle_key(key.code),
            Event::Mouse(mouse) => app.handle_mouse(mouse.kind, mouse.column, mouse.row),
            _ => {}
        }
    }
    Ok(())
}
