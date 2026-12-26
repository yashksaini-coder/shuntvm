//! `:track`: watch an expression being evaluated.

mod canvas;
mod scene;
mod table;

use std::io::{self, Write};

use shuntvm::Engine;

/// Shows how `source` is evaluated, then its result. Variables are left unchanged.
pub fn run(out: &mut dyn Write, engine: &Engine, source: &str) -> io::Result<()> {
    let trace = engine.trace(source);
    if scene::size(source, &trace).is_some() {
        scene::play(source, &trace, &mut |_, _| Ok(()))?;
    } else {
        table::write(out, &trace, false)?;
    }
    match trace.result {
        Ok(value) => writeln!(out, "{value}"),
        Err(err) => writeln!(out, "Error: {err}"),
    }
}
