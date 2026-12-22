//! Interactive REPL CLI for `shuntvm`.

use std::io::{self, BufRead, Write};

use shuntvm::Engine;

fn main() {
    let mut engine = Engine::new();
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    println!("shuntvm v0.1.0 — Type 'exit' or 'quit' to leave.");

    for line in stdin.lock().lines() {
        let Ok(raw) = line else {
            eprintln!("Error: failed reading stdin");
            break;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if matches!(trimmed, "exit" | "quit") {
            break;
        }

        match engine.eval(trimmed) {
            Ok(val) => {
                let _ = writeln!(stdout, "{val}");
            }
            Err(err) => {
                let _ = writeln!(stdout, "Error: {err}");
            }
        }
    }
}
