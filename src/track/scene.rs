//! The animation: turns a [`Trace`] into frames.

use std::io;
use std::time::Duration;

use shuntvm::Trace;

use super::canvas::Canvas;

/// The canvas size the animation of `trace` needs, as `(width, height)`.
/// `None` if it can't be animated (nothing to show, or text that isn't one column per character).
pub fn size(_source: &str, _trace: &Trace) -> Option<(usize, usize)> {
    None
}

/// Plays the animation, passing each distinct frame and how long it stays up to `emit`.
/// Every canvas has the size returned by [`size`]. Stops at the first error from `emit`.
pub fn play(
    _source: &str,
    _trace: &Trace,
    _emit: &mut dyn FnMut(&Canvas, Duration) -> io::Result<()>,
) -> io::Result<()> {
    Ok(())
}
