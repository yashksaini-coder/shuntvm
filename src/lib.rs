//! Zero-panic Shunting-Yard expression compiler and RPN stack virtual machine.

/// Custom error types for `shuntvm`.
pub mod error;
/// Lexical analyzer for converting text into infix tokens.
pub mod lexer;
/// Shunting-Yard parser converting infix tokens to RPN.
pub mod parser;
/// RPN stack virtual machine and stateful variable memory.
pub mod vm;
/// Token, Operator and Function enum and Operator precedence metadata
pub mod token;

use error::ShuntError;
use lexer::tokenize;
use vm::Engine;

/// Evaluates a single expression string using a fresh [`Engine`].
///
/// # Errors
///
/// Returns a typed [`ShuntError`] on lexing, parsing, or evaluation faults.
pub fn eval_str(input: &str) -> Result<f64, ShuntError> {
    let mut engine = Engine::new();
    let tokens = tokenize(input)?;
    engine.eval_tokens(&tokens)
}
