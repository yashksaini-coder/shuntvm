//! Interactive REPL CLI for `shuntvm`.

use std::env;
use std::io::{self, BufRead, IsTerminal, Write};

use editor::{Editor, Input, PROMPT};
use shuntvm::{Engine, ShuntError};
use terminal::Terminal;

mod editor;
mod terminal;
mod track;

/// Writes the value or error an expression ended with.
fn write_result(out: &mut dyn Write, result: Result<f64, ShuntError>) -> io::Result<()> {
    match result {
        Ok(value) => writeln!(out, "{value}"),
        Err(err) => writeln!(out, "Error: {err}"),
    }
}

/// Runs a `:` command, given without the colon.
fn run_command(
    out: &mut dyn Write,
    terminal: Option<&Terminal>,
    engine: &Engine,
    speed: &mut f64,
    command: &str,
) -> io::Result<()> {
    let (name, argument) = command
        .split_once(char::is_whitespace)
        .unwrap_or((command, ""));
    match (name, argument.trim()) {
        ("track", "") => writeln!(
            out,
            "Usage: :track <expression>, for example :track 2 + 3 * 4"
        ),
        ("track", source) => track::run(out, terminal, engine, source, *speed),
        ("speed", argument) => set_speed(out, speed, argument),
        _ => writeln!(
            out,
            "Commands: :track <expression>, :speed <number from 0.25 to 10>"
        ),
    }
}

/// Changes the playback speed of `:track`, or only shows it if `argument` is empty.
fn set_speed(out: &mut dyn Write, speed: &mut f64, argument: &str) -> io::Result<()> {
    if !argument.is_empty() {
        match argument.parse() {
            Ok(wanted) if (0.25..=10.0).contains(&wanted) => *speed = wanted,
            _ => return writeln!(out, "Error: speed must be a number from 0.25 to 10"),
        }
    }
    writeln!(out, "Speed: {speed}")
}

/// Reads a line without editing keys. The prompt is skipped for piped input so scripted output
/// stays clean.
fn read_plain(input: &mut dyn BufRead, out: &mut dyn Write, prompt: bool) -> io::Result<Input> {
    if prompt {
        let _ = write!(out, "{PROMPT}").and_then(|()| out.flush());
    }
    let mut line = String::new();
    if input.read_line(&mut line)? > 0 {
        return Ok(Input::Line(line));
    }
    // Input ended without `exit` (Ctrl+D): leave the shell prompt on its own line.
    if prompt {
        let _ = writeln!(out);
    }
    Ok(Input::End)
}

fn main() {
    let mut engine = Engine::new();
    let mut speed = 2.0;
    let mut stdout = io::stdout();
    let interactive = io::stdin().is_terminal();
    let editable = interactive
        && stdout.is_terminal()
        && env::var_os("TERM").is_none_or(|value| value != "dumb");
    let mut editor = editable.then(Terminal::new).flatten().map(Editor::new);

    // Not `println!`: it panics when the output is closed or full.
    let _ = writeln!(
        stdout,
        "shuntvm v{} — Type 'exit' or 'quit' to leave.",
        env!("CARGO_PKG_VERSION")
    );

    loop {
        let input = match &mut editor {
            Some(editor) => editor.read(&mut io::stdin().lock(), &mut stdout),
            None => read_plain(&mut io::stdin().lock(), &mut stdout, interactive),
        };
        let line = match input {
            Ok(Input::Line(line)) => line,
            Ok(Input::Cancelled) => continue,
            Ok(Input::End) => break,
            Err(_) => {
                let _ = writeln!(io::stderr(), "Error: failed reading stdin");
                break;
            }
        };
        let trimmed = line.trim();
        if matches!(trimmed, "exit" | "quit") {
            break;
        }

        let _ = if let Some(command) = trimmed.strip_prefix(':') {
            let terminal = editor.as_ref().map(Editor::terminal);
            run_command(&mut stdout, terminal, &engine, &mut speed, command)
        } else if trimmed.is_empty() {
            Ok(())
        } else {
            write_result(&mut stdout, engine.eval(trimmed))
        };
    }
}
