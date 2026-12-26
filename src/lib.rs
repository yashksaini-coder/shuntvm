//! Zero-panic Shunting-Yard expression compiler and RPN stack virtual machine.

/// Custom error types for `shuntvm`.
pub mod error;
/// Lexical analyzer for converting text into infix tokens.
pub mod lexer;
/// Shunting-Yard parser converting infix tokens to RPN.
pub mod parser;
/// Token, Operator and Function enum and Operator precedence metadata
pub mod token;
/// Step-by-step recording of one evaluation.
pub mod trace;
/// RPN stack virtual machine and stateful variable memory.
pub mod vm;

pub use error::ShuntError;
pub use trace::{Step, Trace};
pub use vm::Engine;

/// Compiles the README's Rust examples as doctests so they cannot drift from the API.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

/// Evaluates a single expression string using a fresh [`Engine`].
///
/// # Errors
///
/// Returns a typed [`ShuntError`] on lexing, parsing, or evaluation faults.
pub fn eval_str(input: &str) -> Result<f64, ShuntError> {
    Engine::new().eval(input)
}
