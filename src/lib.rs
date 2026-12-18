//! Zero-panic Shunting-Yard expression compiler and RPN stack virtual machine.


/// Custom error types for shuntvm.
pub mod error;
/// Lexical analyzer for tokenizing expressions.
pub mod lexer;
/// Converts infix tokens into postfix (RPN) order using a Vec operator stack
pub mod parser;
/// Token, Operator and Function enum and Operator precedence metadata
pub mod token;
/// RPN stack virtual machine and stateful variable memory.
pub mod vm;