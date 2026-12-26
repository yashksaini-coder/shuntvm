//! A step-by-step recording of one evaluation, made by the real lexer, parser and VM.

use std::ops::Range;

use crate::error::ShuntError;
use crate::token::Token;

/// One thing that happened while evaluating an expression, in the order it happened.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Step {
    /// The lexer cut a token out of the source text.
    Lex {
        /// The token.
        token: Token,
        /// Byte range of the token in the source text.
        span: Range<usize>,
    },
    /// `name =` was set aside until the expression has a value.
    SetAside(String),
    /// The parser sent a number or name straight to the output.
    Through(Token),
    /// The parser put an operator, function or `(` on the operator stack.
    Hold(Token),
    /// The parser moved the top of the operator stack to the output.
    Release {
        /// The token that left the stack.
        token: Token,
        /// The incoming operator or `)` that forced it out, or `None` at the end of input.
        by: Option<Token>,
    },
    /// The parser dropped a matching `(` and `)`.
    CloseGroup,
    /// The VM pushed a number, or the value of a name.
    Push {
        /// The number or name.
        token: Token,
        /// The value pushed.
        value: f64,
    },
    /// The VM popped operands and applied an operator or function.
    Apply {
        /// The operator or function.
        token: Token,
        /// The popped operands, left to right.
        operands: Vec<f64>,
        /// The value pushed back, or `None` if the operation failed.
        value: Option<f64>,
    },
}

/// Every [`Step`] of one evaluation, and how it ended.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Trace {
    /// The steps, up to the end or the first error.
    pub steps: Vec<Step>,
    /// The value, or the error that stopped the evaluation.
    pub result: Result<f64, ShuntError>,
}

/// Receives steps. The closure is never called by `()`, so normal evaluation records nothing.
pub(crate) trait Sink {
    /// Records the step built by `step`.
    fn record(&mut self, step: impl FnOnce() -> Step);
}

impl Sink for () {
    fn record(&mut self, _: impl FnOnce() -> Step) {}
}

impl Sink for Vec<Step> {
    fn record(&mut self, step: impl FnOnce() -> Step) {
        self.push(step());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::Operator;
    use crate::Engine;

    #[test]
    fn records_why_minus_five_squared_is_positive() {
        let trace = Engine::new().trace("-5 ^ 2");
        let neg = Token::Op(Operator::UnaryMinus);
        let pow = Token::Op(Operator::Power);

        assert_eq!(trace.result, Ok(25.0));
        assert_eq!(
            trace.steps,
            vec![
                Step::Lex {
                    token: neg.clone(),
                    span: 0..1
                },
                Step::Lex {
                    token: Token::Number(5.0),
                    span: 1..2
                },
                Step::Lex {
                    token: pow.clone(),
                    span: 3..4
                },
                Step::Lex {
                    token: Token::Number(2.0),
                    span: 5..6
                },
                Step::Hold(neg.clone()),
                Step::Through(Token::Number(5.0)),
                Step::Release {
                    token: neg.clone(),
                    by: Some(pow.clone())
                },
                Step::Hold(pow.clone()),
                Step::Through(Token::Number(2.0)),
                Step::Release {
                    token: pow.clone(),
                    by: None
                },
                Step::Push {
                    token: Token::Number(5.0),
                    value: 5.0
                },
                Step::Apply {
                    token: neg,
                    operands: vec![5.0],
                    value: Some(-5.0)
                },
                Step::Push {
                    token: Token::Number(2.0),
                    value: 2.0
                },
                Step::Apply {
                    token: pow,
                    operands: vec![-5.0, 2.0],
                    value: Some(25.0)
                },
            ]
        );
    }

    #[test]
    fn keeps_the_steps_before_a_failure_and_leaves_variables_alone() {
        let engine = Engine::new();
        let trace = engine.trace("r = 10 / (4 - 4)");

        assert_eq!(trace.result, Err(ShuntError::DivisionByZero));
        assert_eq!(
            trace.steps.last(),
            Some(&Step::Apply {
                token: Token::Op(Operator::Divide),
                operands: vec![10.0, 0.0],
                value: None,
            })
        );
        assert_eq!(engine.trace("r = 7").result, Ok(7.0));
        assert_eq!(
            engine.trace("r").result,
            Err(ShuntError::UndefinedValue(String::from("r")))
        );
    }
}
