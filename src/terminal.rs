//! Reads the keyboard key by key instead of line by line.

use std::fs::File;
use std::io::{self, Read};
use std::process::{self, Command, Stdio};

/// The terminal on stdin, sending every key as it is pressed and not echoing it.
/// Dropping this puts the terminal back as it was.
pub struct Terminal {
    /// The settings to go back to, as `stty` wrote them.
    saved: String,
}

impl Terminal {
    /// Takes over the terminal. `None` if stdin isn't one, or its settings can't be changed.
    pub fn new() -> Option<Self> {
        let terminal = Self {
            saved: stty(&["-g"])?,
        };
        take_over()?;
        Some(terminal)
    }

    /// The window size, as `(columns, rows)`, or `None` if it isn't known.
    #[allow(clippy::unused_self)] // Only makes sense while there is a terminal.
    pub fn size(&self) -> Option<(usize, usize)> {
        parse_size(&stty(&["size"])?)
    }

    /// Hands the terminal back and pauses the program, as Ctrl+Z normally does.
    /// Returns when the shell resumes it.
    pub fn suspend(&self) {
        stty(&[&self.saved]);
        // std can't send signals.
        let _ = Command::new("kill")
            .args(["-TSTP", &process::id().to_string()])
            .status();
        take_over();
    }

    /// Starts noticing keys without waiting for them. `None` if that isn't possible.
    #[allow(clippy::unused_self)] // Only works once the terminal is taken over.
    pub fn watch(&self) -> Option<Watch> {
        // Not `io::stdin()`: it may hold lines that were pasted along with this one.
        let keys = File::open("/dev/tty").ok()?;
        stty(&["min", "0"])?;
        Some(Watch { keys })
    }
}

/// Makes the terminal send every key at once. Ctrl+C and Ctrl+Z become ordinary keys (`-isig`), so
/// they can't end the program before the terminal is put back.
fn take_over() -> Option<String> {
    stty(&[
        "-icanon", "-echo", "-isig", "-iexten", "min", "1", "time", "0",
    ])
}

impl Drop for Terminal {
    fn drop(&mut self) {
        stty(&[&self.saved]);
    }
}

/// Notices key presses. Dropping this makes reads wait for a key again.
pub struct Watch {
    keys: File,
}

impl Watch {
    /// Whether a key was pressed since the last call. The key itself is thrown away.
    pub fn key_pressed(&mut self) -> bool {
        let mut pressed = false;
        let mut keys = [0; 1024];
        while self.keys.read(&mut keys).is_ok_and(|count| count > 0) {
            pressed = true;
        }
        pressed
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.key_pressed();
        stty(&["min", "1"]);
    }
}

/// Runs `stty` on the terminal on stdin. std can't change terminal settings or ask for the size,
/// and asking the system directly needs unsafe code.
fn stty(arguments: &[&str]) -> Option<String> {
    if !cfg!(unix) {
        return None;
    }
    let output = Command::new("stty")
        .args(arguments)
        .stdin(Stdio::inherit())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Reads the `rows columns` line of `stty size`. Terminals that don't know their size say `0 0`.
fn parse_size(text: &str) -> Option<(usize, usize)> {
    let (rows, columns) = text.split_once(' ')?;
    let size = (columns.parse().ok()?, rows.parse().ok()?);
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// A key the prompt understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// A character to insert.
    Char(char),
    /// Finishes the line.
    Enter,
    /// Deletes the character before the cursor.
    Backspace,
    /// Deletes the character under the cursor.
    Delete,
    /// Moves one character left.
    Left,
    /// Moves one character right.
    Right,
    /// Moves one word left.
    WordLeft,
    /// Moves one word right.
    WordRight,
    /// Moves to the start of the line.
    Home,
    /// Moves to the end of the line.
    End,
    /// Goes to the previous line in the history.
    Up,
    /// Goes to the next line in the history.
    Down,
    /// Deletes everything before the cursor.
    CutBefore,
    /// Deletes everything from the cursor on.
    CutAfter,
    /// Deletes the word before the cursor.
    CutWord,
    /// Clears the screen.
    ClearScreen,
    /// Ctrl+C.
    Cancel,
    /// Ctrl+D.
    EndOfInput,
    /// Ctrl+Z.
    Suspend,
    /// Anything else.
    Other,
}

/// Waits for the next key. `None` means the input has ended.
pub fn read_key(input: &mut dyn io::BufRead) -> io::Result<Option<Key>> {
    let Some(byte) = next_byte(input)? else {
        return Ok(None);
    };
    Ok(Some(match byte {
        b'\r' | b'\n' => Key::Enter,
        0x7f | 0x08 => Key::Backspace,
        0x01 => Key::Home,
        0x02 => Key::Left,
        0x03 => Key::Cancel,
        0x04 => Key::EndOfInput,
        0x05 => Key::End,
        0x06 => Key::Right,
        0x0b => Key::CutAfter,
        0x0c => Key::ClearScreen,
        0x0e => Key::Down,
        0x10 => Key::Up,
        0x15 => Key::CutBefore,
        0x17 => Key::CutWord,
        0x1a => Key::Suspend,
        0x1b => read_escape(input)?,
        b'\t' => Key::Char(' '),
        0x00..=0x1f => Key::Other,
        _ => read_char(input, byte)?,
    }))
}

/// Reads the rest of a key that starts with the Escape code, such as an arrow.
fn read_escape(input: &mut dyn io::BufRead) -> io::Result<Key> {
    // Escape was pressed on its own if this isn't part of a code: leave it as the next key.
    let next = peek_byte(input)?;
    if !matches!(next, Some(b'[' | b'O' | b'b' | b'f' | 0x7f)) {
        return Ok(Key::Other);
    }
    input.consume(1);
    match next {
        Some(b'b') => return Ok(Key::WordLeft),
        Some(b'f') => return Ok(Key::WordRight),
        Some(0x7f) => return Ok(Key::CutWord),
        _ => {}
    }
    let mut argument = String::new();
    let end = loop {
        match next_byte(input)? {
            Some(byte @ 0x20..=0x3f) => argument.push(char::from(byte)),
            Some(byte) => break byte,
            None => return Ok(Key::Other),
        }
    };
    // `1;5C` is Ctrl+Right, `1;3C` is Alt+Right.
    let by_word = argument.ends_with(";5") || argument.ends_with(";3");
    Ok(match (end, argument.as_str()) {
        (b'A', _) => Key::Up,
        (b'B', _) => Key::Down,
        (b'C', _) if by_word => Key::WordRight,
        (b'C', _) => Key::Right,
        (b'D', _) if by_word => Key::WordLeft,
        (b'D', _) => Key::Left,
        (b'H', _) | (b'~', "1" | "7") => Key::Home,
        (b'F', _) | (b'~', "4" | "8") => Key::End,
        (b'~', "3") => Key::Delete,
        _ => Key::Other,
    })
}

/// Reads the rest of the UTF-8 character that starts with `first`.
fn read_char(input: &mut dyn io::BufRead, first: u8) -> io::Result<Key> {
    let length = match first {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => 1,
    };
    let mut bytes = vec![first];
    while bytes.len() < length {
        match next_byte(input)? {
            Some(byte) => bytes.push(byte),
            None => break,
        }
    }
    let character = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| text.chars().next())
        .filter(|character| !character.is_control());
    Ok(character.map_or(Key::Other, Key::Char))
}

fn next_byte(input: &mut dyn io::BufRead) -> io::Result<Option<u8>> {
    let byte = peek_byte(input)?;
    if byte.is_some() {
        input.consume(1);
    }
    Ok(byte)
}

fn peek_byte(input: &mut dyn io::BufRead) -> io::Result<Option<u8>> {
    loop {
        match input.fill_buf() {
            Ok(bytes) => return Ok(bytes.first().copied()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_size_stty_prints() {
        assert_eq!(parse_size("24 80"), Some((80, 24)));
        assert_eq!(parse_size("0 0"), None);
        assert_eq!(parse_size(""), None);
    }

    #[test]
    fn reads_every_way_terminals_send_a_key() -> io::Result<()> {
        for (keys, expected) in [
            ("\x1b[A\x1bOA\x10", Key::Up),
            ("\x1b[B\x1bOB\x0e", Key::Down),
            ("\x1b[D\x1bOD\x02", Key::Left),
            ("\x1b[C\x1bOC\x06", Key::Right),
            ("\x1b[H\x1bOH\x1b[1~\x1b[7~\x01", Key::Home),
            ("\x1b[F\x1bOF\x1b[4~\x1b[8~\x05", Key::End),
            ("\x1b[1;5D\x1b[1;3D\x1bb", Key::WordLeft),
            ("\x1b[1;5C\x1b[1;3C\x1bf", Key::WordRight),
            ("\x7f\x08", Key::Backspace),
            ("\x1b[3~", Key::Delete),
            ("\x17\x1b\x7f", Key::CutWord),
            ("\x1b[5~\x1b[15~\x1b[200~\x00", Key::Other),
            ("\u{e9}", Key::Char('\u{e9}')),
        ] {
            let mut input = keys.as_bytes();
            while let Some(key) = read_key(&mut input)? {
                assert_eq!(key, expected, "{keys:?}");
            }
        }
        Ok(())
    }

    #[test]
    fn a_lone_escape_does_not_swallow_the_next_key() -> io::Result<()> {
        let mut input = &b"\x1b5"[..];
        assert_eq!(read_key(&mut input)?, Some(Key::Other));
        assert_eq!(read_key(&mut input)?, Some(Key::Char('5')));
        assert_eq!(read_key(&mut input)?, None);
        Ok(())
    }
}
