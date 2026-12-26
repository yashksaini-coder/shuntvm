//! The prompt: a line you can edit, with a history.

use std::io::{self, BufRead, Write};

use super::terminal::{self, read_key, Key, Terminal};

/// Shown before the line being typed.
pub const PROMPT: &str = "› ";

/// What typing at the prompt led to.
#[derive(Debug, PartialEq, Eq)]
pub enum Input {
    /// A finished line.
    Line(String),
    /// Ctrl+C dropped the line.
    Cancelled,
    /// Ctrl+D or Ctrl+C on an empty line, or the terminal is gone.
    End,
}

/// The text being typed.
#[derive(Default)]
struct Line {
    text: Vec<char>,
    /// How many characters are before the cursor.
    cursor: usize,
}

impl Line {
    fn set(&mut self, text: &str) {
        self.text = text.chars().collect();
        self.cursor = self.text.len();
    }

    /// Where a move of one word to the left ends.
    fn word_left(&self) -> usize {
        let before = self.text.iter().take(self.cursor).rev();
        let gap = before.clone().take_while(|c| !c.is_alphanumeric()).count();
        let word = before.skip(gap).take_while(|c| c.is_alphanumeric()).count();
        self.cursor - gap - word
    }

    /// Where a move of one word to the right ends.
    fn word_right(&self) -> usize {
        let after = self.text.iter().skip(self.cursor);
        let gap = after.clone().take_while(|c| !c.is_alphanumeric()).count();
        let word = after.skip(gap).take_while(|c| c.is_alphanumeric()).count();
        self.cursor + gap + word
    }

    /// Deletes from `start` to the cursor.
    fn cut_from(&mut self, start: usize) {
        self.text.drain(start..self.cursor);
        self.cursor = start;
    }

    /// Applies a key that moves or edits. Other keys do nothing.
    fn edit(&mut self, key: Key) {
        match key {
            Key::Char(character) => {
                self.text.insert(self.cursor, character);
                self.cursor += 1;
            }
            Key::Backspace => self.cut_from(self.cursor.saturating_sub(1)),
            Key::Delete if self.cursor < self.text.len() => {
                self.text.remove(self.cursor);
            }
            Key::Left => self.cursor = self.cursor.saturating_sub(1),
            Key::Right => self.cursor = self.text.len().min(self.cursor + 1),
            Key::WordLeft => self.cursor = self.word_left(),
            Key::WordRight => self.cursor = self.word_right(),
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = self.text.len(),
            Key::CutBefore => self.cut_from(0),
            Key::CutAfter => self.text.truncate(self.cursor),
            Key::CutWord => self.cut_from(self.word_left()),
            _ => {}
        }
    }

    /// The codes that draw the line over itself, sliding it sideways if it is wider than `columns`.
    // ponytail: a double-width character counts as one column, so the end of a long line of them
    // is cut off.
    fn draw(&self, columns: usize) -> String {
        let room = columns.saturating_sub(PROMPT.chars().count() + 1).max(1);
        let start = self.cursor.saturating_sub(room);
        let part = |from, count| self.text.iter().skip(from).take(count).collect::<String>();
        let before = part(start, self.cursor - start);
        let after = part(self.cursor, room - (self.cursor - start));
        // Saves the cursor position (`7`) before the rest of the line, and goes back to it (`8`).
        // Wrapping is off meanwhile (`?7l`), or a window made narrower would gain rows.
        format!("\x1b[?7l\r{PROMPT}{before}\x1b7{after}\x1b[K\x1b8\x1b[?7h")
    }
}

/// Reads lines from a terminal and remembers them.
pub struct Editor {
    terminal: Terminal,
    history: Vec<String>,
}

impl Editor {
    /// An editor for `terminal`, with an empty history.
    pub const fn new(terminal: Terminal) -> Self {
        Self {
            terminal,
            history: Vec::new(),
        }
    }

    /// The terminal the lines come from.
    pub const fn terminal(&mut self) -> &mut Terminal {
        &mut self.terminal
    }

    /// Shows the prompt and lets the user type until the line is finished.
    pub fn read(&mut self, out: &mut dyn Write) -> io::Result<Input> {
        let columns = terminal::size().map_or(80, |(columns, _)| columns);
        let (keys, suspend) = self.terminal.keys();
        read_line(&mut self.history, columns, keys, out, &mut || suspend())
    }
}

fn read_line(
    history: &mut Vec<String>,
    columns: usize,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    suspend: &mut dyn FnMut(),
) -> io::Result<Input> {
    let mut line = Line::default();
    // Which history line is shown. One past the end is the new line, kept in `draft` meanwhile.
    let mut shown = history.len();
    let mut draft = String::new();
    loop {
        out.write_all(line.draw(columns).as_bytes())?;
        out.flush()?;
        let text = || line.text.iter().collect::<String>();
        let Some(key) = read_key(input)? else {
            writeln!(out)?;
            return Ok(Input::End);
        };
        match key {
            Key::Enter => {
                let text = text();
                // All of it, in case part was out of view.
                writeln!(out, "\r{PROMPT}{text}\x1b[K")?;
                if !text.trim().is_empty() && history.last() != Some(&text) {
                    history.push(text.clone());
                }
                return Ok(Input::Line(text));
            }
            Key::Cancel | Key::EndOfInput if line.text.is_empty() => {
                writeln!(out)?;
                return Ok(Input::End);
            }
            Key::Cancel => {
                writeln!(out, "\r{PROMPT}{}^C\x1b[K", text())?;
                return Ok(Input::Cancelled);
            }
            Key::EndOfInput => line.edit(Key::Delete),
            Key::Up | Key::Down => {
                let next = if key == Key::Up {
                    shown.saturating_sub(1)
                } else {
                    history.len().min(shown + 1)
                };
                if next != shown {
                    if shown == history.len() {
                        draft = text();
                    }
                    shown = next;
                    line.set(history.get(shown).unwrap_or(&draft));
                }
            }
            Key::ClearScreen => out.write_all(b"\x1b[H\x1b[2J")?,
            Key::Suspend => {
                writeln!(out)?;
                suspend();
            }
            key => line.edit(key),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: &str = "\x1b[A";
    const DOWN: &str = "\x1b[B";
    const LEFT: &str = "\x1b[D";
    const HOME: &str = "\x1b[H";
    const WORD_LEFT: &str = "\x1b[1;5D";

    /// Types `keys` and returns what each line became.
    fn type_keys(keys: &str) -> io::Result<Vec<Input>> {
        let mut input = keys.as_bytes();
        let mut history = Vec::new();
        let mut lines = Vec::new();
        while !input.is_empty() {
            let mut out = Vec::new();
            lines.push(read_line(
                &mut history,
                80,
                &mut input,
                &mut out,
                &mut || {},
            )?);
        }
        Ok(lines)
    }

    fn last(keys: &str) -> io::Result<String> {
        match type_keys(&format!("{keys}\n"))?.pop() {
            Some(Input::Line(line)) => Ok(line),
            other => Err(io::Error::other(format!("{other:?}"))),
        }
    }

    #[test]
    fn edits_anywhere_in_the_line() -> io::Result<()> {
        assert_eq!(
            last(&format!("1 + 3{LEFT}{LEFT}{LEFT}\x7f + 2 "))?,
            "1 + 2 + 3"
        );
        assert_eq!(last(&format!("+ 2{HOME}1 "))?, "1 + 2");
        assert_eq!(last(&format!("12{LEFT}\x1b[3~3"))?, "13");
        assert_eq!(last(&format!("sin(pi){WORD_LEFT}2 * "))?, "sin(2 * pi)");
        assert_eq!(last(&format!("sin(pi){WORD_LEFT}\x0b2)"))?, "sin(2)");
        assert_eq!(last("1 + total\x172")?, "1 + 2");
        assert_eq!(last("1 + 2\x153")?, "3");
        Ok(())
    }

    #[test]
    fn keys_at_the_ends_of_the_line_do_nothing() -> io::Result<()> {
        assert_eq!(
            last(&format!(
                "\x7f{LEFT}{WORD_LEFT}\x1b[C\x1b[3~\x17\x0b7\x1b[C\x1b[3~"
            ))?,
            "7"
        );
        assert_eq!(last(&format!("{UP}{DOWN}7"))?, "7");
        Ok(())
    }

    #[test]
    fn history_keeps_the_unfinished_line() -> io::Result<()> {
        assert_eq!(last(&format!("1\n2\n3{UP}{UP}"))?, "1");
        assert_eq!(last(&format!("1\n2\n3{UP}{UP}{UP}{DOWN}{DOWN}4"))?, "34");
        assert_eq!(last(&format!("1\n2\n2\n \n{UP}{UP}"))?, "1");
        Ok(())
    }

    #[test]
    fn ctrl_c_drops_the_line_and_ends_an_empty_one() -> io::Result<()> {
        let expected = [Input::Cancelled, Input::Line(String::from("2")), Input::End];
        assert_eq!(type_keys("1\x032\n\x03")?, expected);
        assert_eq!(type_keys("\x04")?, [Input::End]);
        Ok(())
    }

    #[test]
    fn long_lines_slide_to_keep_the_cursor_in_view() {
        let mut line = Line::default();
        line.set("0123456789");
        assert_eq!(line.draw(8), "\x1b[?7l\r› 56789\x1b7\x1b[K\x1b8\x1b[?7h");
        line.edit(Key::Home);
        assert_eq!(line.draw(8), "\x1b[?7l\r› \x1b701234\x1b[K\x1b8\x1b[?7h");
        assert_eq!(line.draw(0), "\x1b[?7l\r› \x1b70\x1b[K\x1b8\x1b[?7h");
    }
}
