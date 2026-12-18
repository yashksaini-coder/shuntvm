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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

impl Operator {
    /// Returns operator precedence (higher binds tighter).
    #[must_use]
    pub const fn precedence(&self) -> u8 {
        match self {
            Self::BitwiseOr => 1,
            Self::BitwiseXor => 2,
            Self::BitwiseAnd => 3,
            Self::ShiftLeft | Self::ShiftRight => 4,
            Self::Add | Self::Subtract => 5,
            Self::Multiply | Self::Divide | Self::Modulo => 6,
            Self::Power => 7,
            Self::UnaryMinus => 8,
        }
    }

    /// Returns `true` if the operator associates right-to-left.
    #[must_use]
    pub const fn is_right_associative(&self) -> bool {
        matches!(self, Self::Power | Self::UnaryMinus)
    }
}
