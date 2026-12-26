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

use super::terminal::{self, Terminal, Watch};

const HINT: &str = "Press any key to skip";

/// Shows how `source` is evaluated, then its result. Variables are left unchanged.
/// Where an animation is possible it plays at `speed`, otherwise the steps are shown as a table.
pub fn run(
    out: &mut dyn Write,
    terminal: Option<&mut Terminal>,
    engine: &Engine,
    source: &str,
    speed: f64,
) -> io::Result<()> {
    let trace = engine.trace(source);
    let styled = io::stdout().is_terminal() && allows_escape_codes();
    let animated = match terminal {
        Some(terminal) if styled => animate(out, terminal, source, &trace, speed)?,
        _ => false,
    };
    if !animated {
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
fn animate(
    out: &mut dyn Write,
    terminal: &mut Terminal,
    source: &str,
    trace: &Trace,
    speed: f64,
) -> io::Result<bool> {
    let Some((width, height)) = scene::size(source, trace) else {
        return Ok(false);
    };
    let Some((columns, rows)) = terminal::size() else {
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
    let Some(mut keys) = terminal.watch() else {
        return Ok(false);
    };

    let mut painter = term::Painter::new(out, width, height)?;
    write!(out, "{HINT}\r")?;
    let mut due = Instant::now();
    // The latest frame, once a key was pressed. Only the last of them is drawn.
    let mut skipped = None;
    scene::play(source, trace, &mut |canvas, hold| {
        if skipped.is_some() || keys.key_pressed() {
            skipped = Some(canvas.clone());
            return Ok(());
        }
        painter.draw(out, canvas)?;
        due += hold.div_f64(speed);
        wait_until(due, &mut keys, &mut || skipped = Some(canvas.clone()));
        // When running late, carry on from here instead of rushing.
        due = due.max(Instant::now());
        Ok(())
    })?;
    if let Some(last) = skipped {
        painter.draw(out, &last)?;
    }
    write!(out, "\x1b[K")?;
    Ok(true)
}

/// Sleeps until `due`, or calls `skip` as soon as a key is pressed.
fn wait_until(due: Instant, keys: &mut Watch<'_>, skip: &mut dyn FnMut()) {
    const PATIENCE: Duration = Duration::from_millis(50);
    loop {
        let left = due.saturating_duration_since(Instant::now());
        thread::sleep(left.min(PATIENCE));
        if left <= PATIENCE {
            return;
        }
        if keys.key_pressed() {
            return skip();
        }
    }
}
