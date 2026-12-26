//! Interactive REPL CLI for `shuntvm`.

use std::io::{self, BufRead, IsTerminal, Write};

use shuntvm::{Engine, ShuntError};

mod track;

/// Shows the input prompt. Skipped for piped input so scripted output stays clean.
fn prompt(stdout: &mut io::Stdout, interactive: bool) {
    if interactive {
        let _ = write!(stdout, "› ").and_then(|()| stdout.flush());
    }
}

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
        ("track", source) => track::run(out, engine, source, *speed),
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

fn main() {
    let mut engine = Engine::new();
    let mut speed = 1.0;
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let interactive = stdin.is_terminal();

    // Not `println!`: it panics when the output is closed or full.
    let _ = writeln!(
        stdout,
        "shuntvm v{} — Type 'exit' or 'quit' to leave.",
        env!("CARGO_PKG_VERSION")
    );
    prompt(&mut stdout, interactive);

    for line in stdin.lock().lines() {
        let Ok(raw) = line else {
            let _ = writeln!(io::stderr(), "Error: failed reading stdin");
            break;
        };
        let trimmed = raw.trim();
        if matches!(trimmed, "exit" | "quit") {
            return;
        }

        let _ = if let Some(command) = trimmed.strip_prefix(':') {
            run_command(&mut stdout, &engine, &mut speed, command)
        } else if trimmed.is_empty() {
            Ok(())
        } else {
            write_result(&mut stdout, engine.eval(trimmed))
        };
        prompt(&mut stdout, interactive);
    }

    // Input ended without `exit` (Ctrl+D): leave the shell prompt on its own line.
    if interactive {
        let _ = writeln!(stdout);
    }
}
