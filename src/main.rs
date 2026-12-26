//! Interactive REPL CLI for `shuntvm`.

use std::io::{self, BufRead, IsTerminal, Write};

use shuntvm::Engine;

mod track;

/// Shows the input prompt. Skipped for piped input so scripted output stays clean.
fn prompt(stdout: &mut io::Stdout, interactive: bool) {
    if interactive {
        let _ = write!(stdout, "› ").and_then(|()| stdout.flush());
    }
}

fn main() {
    let mut engine = Engine::new();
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
        if trimmed.is_empty() {
            prompt(&mut stdout, interactive);
            continue;
        }
        if matches!(trimmed, "exit" | "quit") {
            return;
        }

        if let Some(source) = trimmed.strip_prefix(":track ") {
            let _ = track::run(&mut stdout, &engine, source.trim());
            prompt(&mut stdout, interactive);
            continue;
        }

        match engine.eval(trimmed) {
            Ok(val) => {
                let _ = writeln!(stdout, "{val}");
            }
            Err(err) => {
                let _ = writeln!(stdout, "Error: {err}");
            }
        }
        prompt(&mut stdout, interactive);
    }

    // Input ended without `exit` (Ctrl+D): leave the shell prompt on its own line.
    if interactive {
        let _ = writeln!(stdout);
    }
}
