//! Draws canvases on the terminal, over each other, without leaving the normal screen.

use std::env;
use std::fs::File;
use std::io::{self, Read, Write};
use std::process::{Command, Stdio};

use super::canvas::{Canvas, Color, Style};

/// The size of the terminal on stdin, as `(columns, rows)`, or `None` if it can't be found out.
pub fn size() -> Option<(usize, usize)> {
    if !cfg!(unix) {
        return None;
    }
    // std can't ask for the size, and asking the system directly needs unsafe code.
    let output = Command::new("stty")
        .arg("size")
        .stdin(Stdio::inherit())
        .output()
        .ok()?;
    parse_size(std::str::from_utf8(&output.stdout).ok()?)
}

/// Reads the `rows columns` line of `stty size`. Terminals that don't know their size say `0 0`.
fn parse_size(text: &str) -> Option<(usize, usize)> {
    let (rows, columns) = text.trim().split_once(' ')?;
    let size = (columns.parse().ok()?, rows.parse().ok()?);
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// Throws away anything typed since the last line was read. Nothing happens if that isn't possible.
///
/// Keys typed during the animation are wiped from the screen, so keeping them would slip invisible
/// text into the next expression.
pub fn discard_input() {
    let stty = |settings: &str| {
        let output = Command::new("stty")
            .args(settings.split(' '))
            .stdin(Stdio::inherit())
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    if !cfg!(unix) {
        return;
    }
    // Not `io::stdin()`: the prompt loop holds its lock.
    let (Some(saved), Ok(mut keys)) = (stty("-g"), File::open("/dev/tty")) else {
        return;
    };
    // Makes reads return at once, even without a finished line.
    if stty("-icanon min 0 time 0").is_some() {
        let mut typed = [0; 1024];
        while keys.read(&mut typed).is_ok_and(|count| count > 0) {}
    }
    stty(&saved);
}

/// Whether the terminal says it can show 24-bit colour.
fn has_truecolor() -> bool {
    env::var("COLORTERM").is_ok_and(|value| matches!(value.as_str(), "truecolor" | "24bit"))
}

/// Draws canvases of one size in place.
///
/// Between frames the cursor waits on the row below the drawing with colours reset, so the shell
/// gets a usable terminal back even if Ctrl+C kills the program.
pub struct Painter {
    shown: Canvas,
    width: usize,
    height: usize,
    truecolor: bool,
}

impl Painter {
    /// Makes room for the drawing, scrolling the screen if the cursor is near the bottom.
    /// The terminal must have at least one more row and column than the canvas.
    pub fn new(out: &mut dyn Write, width: usize, height: usize) -> io::Result<Self> {
        let room = format!("\r\x1b[J{}", "\r\n".repeat(height));
        out.write_all(room.as_bytes())?;
        out.flush()?;
        Ok(Self {
            shown: Canvas::new(width, height),
            width,
            height,
            truecolor: has_truecolor(),
        })
    }

    /// Replaces the drawing with `canvas`, which must have the size given to [`Painter::new`].
    pub fn draw(&mut self, out: &mut dyn Write, canvas: &Canvas) -> io::Result<()> {
        let frame = self.changes(canvas);
        self.shown.clone_from(canvas);
        out.write_all(frame.as_bytes())?;
        out.flush()
    }

    /// The text and escape codes that turn the drawing on screen into `canvas`.
    fn changes(&self, canvas: &Canvas) -> String {
        let parked = (0, self.height);
        let mut frame = String::new();
        let mut cursor = parked;
        let mut style = None;
        for (y, (old, new)) in self.shown.rows().zip(canvas.rows()).enumerate() {
            for (x, (was, cell)) in old.iter().zip(new).enumerate().take(self.width) {
                if was == cell {
                    continue;
                }
                if cursor != (x, y) {
                    move_cursor(&mut frame, cursor.1, (x, y));
                }
                let wanted = (cell.style, is_edge(cell.ch));
                if style != Some(wanted) {
                    frame.push_str(&style_code(wanted.0, wanted.1, self.truecolor));
                    style = Some(wanted);
                }
                frame.push(cell.ch);
                cursor = (x + 1, y);
            }
        }
        frame.push_str("\x1b[0m");
        move_cursor(&mut frame, cursor.1, parked);
        // Wipes keys typed during the animation, which the terminal echoes here.
        // ponytail: an echoed Enter still moves the drawing down a row; preventing it means turning
        // echo off, and Ctrl+C would then leave it off.
        frame.push_str("\x1b[K");
        frame
    }
}

/// Moves the cursor from row `from` to column `x` of row `y`.
fn move_cursor(frame: &mut String, from: usize, (x, y): (usize, usize)) {
    use std::fmt::Write as _;

    frame.push('\r');
    // Terminals read a distance of 0 as 1, so those moves are left out.
    for (distance, direction) in [
        (from.saturating_sub(y), 'A'),
        (y.saturating_sub(from), 'B'),
        (x, 'C'),
    ] {
        if distance > 0 {
            let _ = write!(frame, "\x1b[{distance}{direction}");
        }
    }
}

/// Whether `ch` draws the top or bottom of a car, which must match its solid middle.
const fn is_edge(ch: char) -> bool {
    matches!(ch, '▄' | '▀')
}

/// The escape code that switches from any style to `style`. Text without a background is adjusted
/// so it can be read on light and dark terminals, unless it must be the `exact` colour.
fn style_code(style: Style, exact: bool, truecolor: bool) -> String {
    let mut code = String::from("\x1b[0");
    if style.bold {
        code.push_str(";1");
    }
    match (style.fg, style.bg) {
        // The terminal's own text colour, which is readable on light and dark backgrounds.
        (Color::Paper, None) if !exact => {}
        // Muted is too pale for a light background. Rail is readable on both.
        (Color::Muted, None) if !exact => code.push_str(&color_code(38, Color::Rail, truecolor)),
        (fg, _) => code.push_str(&color_code(38, fg, truecolor)),
    }
    if let Some(bg) = style.bg {
        code.push_str(&color_code(48, bg, truecolor));
    }
    code.push('m');
    code
}

/// The part of a style code that sets the text (`layer` 38) or background (48) colour.
fn color_code(layer: u8, color: Color, truecolor: bool) -> String {
    // Each colour with the nearest of the 256 standard ones.
    let ((red, green, blue), nearest) = match color {
        Color::Ink => ((0x12, 0x10, 0x0E), 233),
        Color::Paper => ((0xF3, 0xEB, 0xDD), 254),
        Color::Muted => ((0xB0, 0xA4, 0x94), 144),
        Color::Dim => ((0x6E, 0x65, 0x5A), 241),
        Color::Rail => ((0x8A, 0x7B, 0x69), 101),
        Color::Yellow => ((0xF2, 0xB8, 0x4B), 215),
        Color::Teal => ((0x6F, 0xC3, 0xB2), 73),
        Color::Orange => ((0xF0, 0x78, 0x4A), 209),
        Color::Red => ((0xF0, 0x68, 0x6B), 203),
    };
    if truecolor {
        format!(";{layer};2;{red};{green};{blue}")
    } else {
        format!(";{layer};5;{nearest}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: &str = "\x1b[0m";

    /// A terminal that knows only the codes the painter uses. Cells remember their style code.
    struct Screen {
        rows: Vec<Vec<(char, String)>>,
        columns: usize,
        x: usize,
        y: usize,
        style: String,
    }

    impl Screen {
        fn new(columns: usize, rows: usize, cursor_row: usize) -> Self {
            let mut screen = Self {
                rows: Vec::new(),
                columns,
                x: 0,
                y: cursor_row,
                style: String::from(PLAIN),
            };
            screen.rows = vec![screen.blank(); rows];
            screen
        }

        fn blank(&self) -> Vec<(char, String)> {
            vec![(' ', String::from(PLAIN)); self.columns]
        }

        fn show(&mut self, output: &str) {
            let mut rest = output;
            while let Some(ch) = rest.chars().next() {
                if let Some(code) = rest.strip_prefix("\x1b[") {
                    let end = code.find(|c: char| c.is_ascii_alphabetic());
                    assert!(end.is_some(), "unfinished escape code");
                    let (argument, tail) = code.split_at(end.unwrap_or_default());
                    let (action, tail) = tail.split_at(1);
                    self.control(argument, action);
                    rest = tail;
                } else {
                    self.print(ch);
                    rest = &rest[ch.len_utf8()..];
                }
            }
        }

        fn print(&mut self, ch: char) {
            match ch {
                '\r' => self.x = 0,
                '\n' if self.y + 1 == self.rows.len() => {
                    self.rows.remove(0);
                    self.rows.push(self.blank());
                }
                '\n' => self.y += 1,
                _ => {
                    assert!(self.x + 1 < self.columns, "wrote in the last column");
                    self.rows[self.y][self.x] = (ch, self.style.clone());
                    self.x += 1;
                }
            }
        }

        fn control(&mut self, argument: &str, action: &str) {
            let distance = argument.parse::<usize>().unwrap_or(1).max(1);
            match action {
                "A" => self.y = self.y.saturating_sub(distance),
                "B" => self.y = (self.y + distance).min(self.rows.len() - 1),
                "C" => self.x = (self.x + distance).min(self.columns - 1),
                "m" => self.style = format!("\x1b[{argument}m"),
                "J" | "K" => {
                    let blank = self.blank();
                    self.rows[self.y][self.x..].clone_from_slice(&blank[self.x..]);
                    if action == "J" {
                        self.rows[self.y + 1..].fill(blank);
                    }
                }
                _ => assert_eq!(action, "a known escape code"),
            }
        }
    }

    fn canvases() -> [Canvas; 4] {
        let car = Style::new(Color::Ink).on(Color::Yellow).bold();
        let mut first = Canvas::new(8, 3);
        first.put(0, 0, "┌──────┐", Style::new(Color::Rail));
        first.put(2, 1, "3.5", car);
        first.put(0, 2, "muted", Style::new(Color::Muted));
        let mut second = Canvas::new(8, 3);
        second.put(5, 1, "3.5", car);
        second.put(1, 2, "text", Style::new(Color::Paper));
        [first, second.clone(), second, Canvas::new(8, 3)]
    }

    fn check(rows: usize, cursor_row: usize, truecolor: bool) -> io::Result<()> {
        let mut screen = Screen::new(9, rows, cursor_row);
        let mut out = Vec::new();
        let mut painter = Painter::new(&mut out, 8, 3)?;
        painter.truecolor = truecolor;
        screen.show(&String::from_utf8_lossy(&out));

        for canvas in canvases() {
            out.clear();
            painter.draw(&mut out, &canvas)?;
            screen.show(&String::from_utf8_lossy(&out));

            assert_eq!((screen.x, screen.style.as_str()), (0, PLAIN));
            let top = screen.y - 3;
            for (row, cells) in screen.rows[top..].iter().zip(canvas.rows()) {
                let expected: Vec<_> = cells
                    .iter()
                    .map(|cell| (cell.ch, style_code(cell.style, is_edge(cell.ch), truecolor)))
                    .collect();
                assert_eq!(row[..8], expected);
            }
        }
        Ok(())
    }

    #[test]
    fn screen_matches_each_canvas_wherever_the_cursor_starts() -> io::Result<()> {
        check(10, 0, true)?;
        check(10, 8, true)?;
        check(10, 9, false)?;
        check(4, 3, false)
    }

    #[test]
    fn sends_only_the_cells_that_changed() -> io::Result<()> {
        let mut out = Vec::new();
        let mut painter = Painter::new(&mut out, 8, 3)?;
        let mut canvas = Canvas::new(8, 3);
        canvas.put(0, 0, "abcdefgh", Style::new(Color::Paper));
        painter.draw(&mut out, &canvas)?;

        out.clear();
        canvas.put(4, 0, "X", Style::new(Color::Paper));
        painter.draw(&mut out, &canvas)?;
        assert_eq!(
            String::from_utf8_lossy(&out),
            "\r\x1b[3A\x1b[4C\x1b[0mX\x1b[0m\r\x1b[3B\x1b[K"
        );
        Ok(())
    }

    #[test]
    fn reads_the_size_stty_prints() {
        assert_eq!(parse_size("24 80\n"), Some((80, 24)));
        assert_eq!(parse_size("0 0\n"), None);
        assert_eq!(parse_size(""), None);
    }
}
