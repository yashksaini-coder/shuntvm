//! Defines the Token, Operator and Function enums, plus Operator precedence metadata.

/// A lexical token in an expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// A floating-point number.
    Number(f64),
    /// An identifier name.
    Identifier(String),
    /// An operator token.
    Op(Operator),
    /// A function token.
    Func(Function),
    /// An assignment operator.
    Assign,
    /// An opening parenthesis.
    LeftParen,
    /// A closing parenthesis.
    RightParen,
}

/// A supported mathematical function.
#[derive(Debug, Clone, PartialEq)]
pub enum Function {
    /// Sine function.
    Sin,
    /// Cosine function.
    Cos,
    /// Absolute value function.
    Abs,
    /// Square root function.
    Sqrt,
    /// Logarithm function.
    Log,
    /// Factorial function.
    Fact,
}

/// A supported arithmetic or bitwise operator.
#[derive(Debug, Clone, PartialEq)]
pub enum Operator {
    /// Addition operator.
    Add,
    /// Subtraction operator.
    Subtract,
    /// Multiplication operator.
    Multiply,
    /// Division operator.
    Divide,
    /// Modulo operator.
    Modulo,
    /// Exponentiation operator.
    Power,
    /// Unary minus operator.
    UnaryMinus,
    /// Bitwise AND operator.
    BitwiseAnd,
    /// Bitwise OR operator.
    BitwiseOr,
    /// Bitwise XOR operator.
    BitwiseXor,
    /// Left shift operator.
    ShiftLeft,
    /// Right shift operator.
    ShiftRight,
}
