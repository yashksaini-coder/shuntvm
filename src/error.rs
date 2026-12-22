use std::fmt;

///Making a custom error `ShuntError` for this cli tool
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShuntError {
    ///Triggers when there is a invalid or malformed character during tokenization
    InvalidToken(String),

    ///Found an opening  paranthesis either of ( else ) type
    MismatchedParenthesis,

    ///Invalid numeric items like 12.3.4 or 0xZadefc
    MalformedNumber(String),

    ///If the input is empty or contains only whitespace
    EmptyExpression,

    ///Operator popped ``.pop()`` on an empty string
    StackUnderflow(String),

    ///Evaluation finishes with more than 1 value on the stack (5 5)
    TrailingValues(usize),

    ///Attempted / or % where divisor is 0.0
    DivisionByZero,

    ///Math out of bounds (sqrt(-1), negative factorial)
    DomainError(String),

    ///Identifier lookup returns None from memory
    UndefinedValue(String),

    ///Bitwise op or factorial called on a float with a fractional part
    IntegerRequired(String),

    ///Attempted to assign to a built-in constant (`pi`, `e`)
    ConstantAssignment(String),
}

impl fmt::Display for ShuntError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidToken(tok) => write!(f, "invalid token: '{tok}'"),
            Self::MismatchedParenthesis => write!(f, "Unmatched Paranthesis error"),
            Self::MalformedNumber(tok) => write!(f, "Malformed number literal: '{tok}'"),
            Self::EmptyExpression => write!(f, "The input is empty!"),
            Self::StackUnderflow(ctx) => write!(f, "stack underflow: {ctx}"),
            Self::TrailingValues(count) => {
                write!(f, "trailing values left on stack: {count} remaining")
            }
            Self::DivisionByZero => write!(f, "division by zero"),
            Self::DomainError(msg) => write!(f, "math domain error: {msg}"),
            Self::UndefinedValue(name) => write!(f, "undefined variable: '{name}'"),
            Self::IntegerRequired(op) => write!(f, "integer operand required for '{op}'"),
            Self::ConstantAssignment(name) => write!(f, "cannot assign to constant '{name}'"),
        }
    }
}

impl std::error::Error for ShuntError {}
