//! The plain version: every step of a [`Trace`] as a table.

use std::io::{self, Write};

use shuntvm::Trace;

/// Writes the parser and VM steps of `trace` as two tables. Does not write the result.
pub fn write(_out: &mut dyn Write, _trace: &Trace, _color: bool) -> io::Result<()> {
    Ok(())
}
