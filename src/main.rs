use std::io;

use crossterm::{execute, style::ResetColor};
use whyed_code::app::App;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = App::new()?;

    app.initialize();
    let result = app.run();

    execute!(io::stdout(), ResetColor)?;

    result
}
