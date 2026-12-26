//! `:track`: watch an expression being evaluated.

mod canvas;
mod scene;
mod table;
mod term;

use std::env;
use std::io::{self, IsTerminal, Write};
use std::thread;
use std::time::{Duration, Instant};

use shuntvm::{Engine, Step, Trace};

/// A frame this late means the program was paused with Ctrl+Z. The shell has written over the
/// drawing since, so it starts again on fresh rows.
const PAUSED: Duration = Duration::from_millis(500);

/// Shows how `source` is evaluated, then its result. Variables are left unchanged.
/// Where an animation is possible it plays at `speed`, otherwise the steps are shown as a table.
pub fn run(out: &mut dyn Write, engine: &Engine, source: &str, speed: f64) -> io::Result<()> {
    let trace = engine.trace(source);
    let styled = io::stdout().is_terminal() && allows_escape_codes();
    if !(styled && animate(out, source, &trace, speed)?) {
        table::write(out, &trace, styled)?;
        // Nothing was drawn if the text could not even be read.
        if trace
            .steps
            .iter()
            .any(|step| !matches!(step, Step::Lex { .. }))
        {
            writeln!(out)?;
        }
    }
    let assigned =
        trace.result.is_ok() && (trace.steps.iter()).any(|step| matches!(step, Step::SetAside(_)));
    super::write_result(out, trace.result)?;
    if assigned {
        writeln!(
            out,
            "Only shown, not saved. To save it, enter it without :track."
        )?;
    }
    Ok(())
}

/// Whether the environment lets us use colours and move the cursor.
fn allows_escape_codes() -> bool {
    env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
        && env::var_os("TERM").is_none_or(|value| value != "dumb")
}

/// Plays the animation. Returns `false` if it can't be shown on this terminal.
fn animate(out: &mut dyn Write, source: &str, trace: &Trace, speed: f64) -> io::Result<bool> {
    if !io::stdin().is_terminal() {
        return Ok(false);
    }
    let Some((width, height)) = scene::size(source, trace) else {
        return Ok(false);
    };
    let Some((columns, rows)) = term::size() else {
        return Ok(false);
    };
    if columns <= width || rows <= height {
        writeln!(
            out,
            "Window too small to animate: needs {} columns x {} rows.",
            width + 1,
            height + 1
        )?;
        return Ok(false);
    }

    let mut painter = term::Painter::new(out, width, height)?;
    let mut due = Instant::now();
    let played = scene::play(source, trace, &mut |canvas, hold| {
        if due.elapsed() > PAUSED {
            painter = term::Painter::new(out, width, height)?;
        }
        painter.draw(out, canvas)?;
        due += hold.div_f64(speed);
        let now = Instant::now();
        thread::sleep(due.saturating_duration_since(now));
        // When running late, carry on from here instead of rushing.
        due = due.max(now);
        Ok(())
    });
    term::discard_input();
    played.map(|()| true)
}
