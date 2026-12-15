use crossterm::{
    cursor, execute,
    style::{Attribute, Color, Print, ResetColor, SetAttribute, SetForegroundColor},
    terminal::{self, Clear, ClearType},
};
use std::{
    io::{self, Write},
    time::Duration,
};

pub const ORANGE: Color = Color::Rgb {
    r: 232,
    g: 149,
    b: 91,
};
pub const WHITE: Color = Color::Rgb {
    r: 230,
    g: 230,
    b: 230,
};
pub const GRAY: Color = Color::Rgb {
    r: 58,
    g: 58,
    b: 58,
};
pub const GRAY_DIM: Color = Color::Rgb {
    r: 110,
    g: 110,
    b: 110,
};
pub const GRAY_SOFT: Color = Color::Rgb {
    r: 154,
    g: 154,
    b: 154,
};
pub const RED: Color = Color::Rgb {
    r: 220,
    g: 80,
    b: 80,
};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const TAGLINE: &str = "Ваш ИИ напарник по программированию.";
const TITLE: &str = "Добро пожаловать в Whyed Code";
const VERSION_LABEL: &str = "Версия: ";
const BANNER_WIDTH: usize = 60;
const ANIM_DELAY_MS: u64 = 5;
const INDENT: usize = 7;
const ARROW_GAP: usize = 5;
const MAX_LINE: usize = 88;
const ASSISTANT_LABEL: &str = "Whyed";
const SYSTEM_LABEL: &str = "Система";

enum Row {
    Empty,
    Title,
    Tagline,
    Meta,
}

pub fn clear() {
    let mut out = io::stdout();

    let _ = execute!(
        out,
        Clear(ClearType::All),
        Clear(ClearType::Purge),
        cursor::MoveTo(0, 0)
    );

    let _ = out.flush();
}

pub fn banner() {
    let mut out = io::stdout();

    let top = format!("╭{}╮", "─".repeat(BANNER_WIDTH + 2));
    let bottom = format!("╰{}╯", "─".repeat(BANNER_WIDTH + 2));

    let _ = execute!(
        out,
        SetForegroundColor(GRAY),
        Print(format!("{}\r\n", top)),
        ResetColor
    );

    let rows = [
        Row::Empty,
        Row::Title,
        Row::Tagline,
        Row::Empty,
        Row::Meta,
        Row::Empty,
    ];

    for row in rows {
        let width = match row {
            Row::Empty => 0,
            Row::Title => 3 + TITLE.chars().count(),
            Row::Tagline => 3 + TAGLINE.chars().count(),
            Row::Meta => 3 + VERSION_LABEL.chars().count() + APP_VERSION.chars().count() + 1,
        };

        let padding = BANNER_WIDTH.saturating_sub(width);

        let _ = execute!(out, SetForegroundColor(GRAY), Print("│ "), ResetColor);

        match row {
            Row::Title => {
                let _ = execute!(
                    out,
                    SetForegroundColor(ORANGE),
                    Print("✻"),
                    ResetColor,
                    Print("  "),
                    SetForegroundColor(WHITE),
                    SetAttribute(Attribute::Bold),
                    Print(TITLE),
                    SetAttribute(Attribute::Reset),
                    ResetColor
                );
            }

            Row::Tagline => {
                let _ = execute!(
                    out,
                    Print("   "),
                    SetForegroundColor(GRAY_SOFT),
                    Print(TAGLINE),
                    ResetColor
                );
            }

            Row::Meta => {
                let _ = execute!(
                    out,
                    Print("   "),
                    SetForegroundColor(GRAY_DIM),
                    Print(VERSION_LABEL),
                    ResetColor,
                    SetForegroundColor(ORANGE),
                    Print(format!("v{}", APP_VERSION)),
                    ResetColor
                );
            }

            Row::Empty => {}
        }

        let _ = execute!(
            out,
            Print(" ".repeat(padding + 1)),
            SetForegroundColor(GRAY),
            Print("│"),
            ResetColor,
            Print("\r\n")
        );
    }

    let _ = execute!(
        out,
        SetForegroundColor(GRAY),
        Print(format!("{}\r\n\r\n", bottom)),
        ResetColor
    );

    let _ = out.flush();
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();

    for paragraph in text.split('\n') {
        if paragraph.trim().is_empty() {
            lines.push(String::new());
            continue;
        }

        let mut words: Vec<String> = Vec::new();
        for word in paragraph.split_whitespace() {
            if word.chars().count() <= width {
                words.push(word.to_string());
            } else {
                let chars: Vec<char> = word.chars().collect();
                for chunk in chars.chunks(width.max(1)) {
                    words.push(chunk.iter().collect());
                }
            }
        }

        let mut line = String::new();
        let mut length = 0usize;

        for word in &words {
            let word_length = word.chars().count();

            if length > 0 && length + 1 + word_length > width {
                lines.push(std::mem::take(&mut line));
                length = 0;
            }

            if length > 0 {
                line.push(' ');
                length += 1;
            }

            line.push_str(word);
            length += word_length;
        }

        if !line.is_empty() {
            lines.push(line);
        }
    }

    if lines.is_empty() {
        lines.push(String::new());
    }

    lines
}

fn print_message(label: &str, color: Color, bold: bool, message: &str, animated: bool) {
    let mut out = io::stdout();

    let prefix = INDENT + label.chars().count() + ARROW_GAP;
    let columns = terminal::size().map(|(w, _)| w as usize).unwrap_or(80);
    let width = columns.saturating_sub(prefix + 2).clamp(20, MAX_LINE);
    let lines = wrap(message, width);
    let joined = lines.join(&format!("\r\n{}", " ".repeat(prefix)));

    let _ = execute!(
        out,
        Print(format!("\r\n{}", " ".repeat(INDENT))),
        SetForegroundColor(color)
    );

    if bold {
        let _ = execute!(out, SetAttribute(Attribute::Bold));
    }

    let _ = execute!(
        out,
        Print(label),
        SetAttribute(Attribute::Reset),
        ResetColor,
        Print("  "),
        SetForegroundColor(color),
        Print("❯"),
        ResetColor,
        Print("  ")
    );

    let _ = out.flush();

    if animated {
        let chars: Vec<char> = joined.chars().collect();
        let (chunk_size, delay_ms) = if chars.len() > 1800 {
            (32, 1)
        } else {
            (8, ANIM_DELAY_MS)
        };

        for chunk in chars.chunks(chunk_size) {
            let piece: String = chunk.iter().collect();

            let _ = execute!(out, SetForegroundColor(WHITE), Print(piece), ResetColor);
            let _ = out.flush();

            std::thread::sleep(Duration::from_millis(delay_ms));
        }
    } else {
        let _ = execute!(out, SetForegroundColor(WHITE), Print(joined), ResetColor);
    }

    let _ = execute!(out, ResetColor, Print("\r\n\r\n"));
    let _ = out.flush();
}

pub fn system_message(message: &str) {
    print_message(SYSTEM_LABEL, ORANGE, false, message, false);
}

pub fn system_error(message: &str) {
    print_message(SYSTEM_LABEL, RED, false, message, false);
}

pub fn assistant_message(message: &str) {
    print_message(ASSISTANT_LABEL, ORANGE, true, message, true);
}
