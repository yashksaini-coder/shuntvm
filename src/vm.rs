//! Stack-based virtual machine for evaluating Reverse Polish Notation (RPN) tokens.

use std::collections::HashMap;

use crate::error::ShuntError;
use crate::lexer::{tokenize, tokenize_with};
use crate::parser::parse_with;
use crate::token::{Function, Operator, Token};
use crate::trace::{Sink, Step, Trace};

/// Built-in constants. They are seeded into every engine and cannot be reassigned.
const CONSTANTS: [(&str, f64); 2] = [("pi", std::f64::consts::PI), ("e", std::f64::consts::E)];

/// Stateful evaluator holding constants, `ans`, and user-defined variables.
#[derive(Debug, Clone)]
pub struct Engine {
    vars: HashMap<String, f64>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// Creates a new engine pre-seeded with `pi`, `e`, and `ans = 0.0`.
    #[must_use]
    pub fn new() -> Self {
        let mut vars: HashMap<String, f64> = CONSTANTS
            .iter()
            .map(|(name, value)| (String::from(*name), *value))
            .collect();
        vars.insert(String::from("ans"), 0.0);
        Self { vars }
    }

    /// Lexes and evaluates one line of input (supporting optional `ident = expr` assignment).
    ///
    /// # Errors
    ///
    /// Returns a typed [`ShuntError`] on lexing, parsing, or evaluation faults.
    pub fn eval(&mut self, input: &str) -> Result<f64, ShuntError> {
        let tokens = tokenize(input)?;
        self.eval_tokens(&tokens)
    }

    /// Evaluates one line of input, recording every step. Variables are left unchanged.
    #[must_use]
    pub fn trace(&self, input: &str) -> Trace {
        let mut steps = Vec::new();
        let result = tokenize_with(input, &mut steps)
            .and_then(|tokens| self.compute(&tokens, &mut steps).map(|(_, value)| value));
        Trace { steps, result }
    }

    /// Evaluates an infix token stream (supporting optional `ident = expr` assignment).
    ///
    /// # Errors
    ///
    /// Returns a typed [`ShuntError`] on parse failure, stack underflow,
    /// division by zero, domain violations, invalid integer operands, or an
    /// attempt to assign to a built-in constant.
    pub fn eval_tokens(&mut self, tokens: &[Token]) -> Result<f64, ShuntError> {
        let (names, value) = self.compute(tokens, &mut ())?;
        for name in names {
            self.vars.insert(name.clone(), value);
        }
        self.vars.insert(String::from("ans"), value);
        Ok(value)
    }

    /// Computes an infix token stream, returning its value and the names to assign it to.
    fn compute<'t>(
        &self,
        tokens: &'t [Token],
        sink: &mut impl Sink,
    ) -> Result<(Vec<&'t String>, f64), ShuntError> {
        // Peel `a = b = ...` in a loop: recursing per name would let a long chain overflow the stack.
        let mut names = Vec::new();
        let mut expr = tokens;
        while let [Token::Identifier(name), Token::Assign, rest @ ..] = expr {
            if CONSTANTS.iter().any(|(constant, _)| constant == name) {
                return Err(ShuntError::ConstantAssignment(name.clone()));
            }
            if rest.is_empty() {
                return Err(ShuntError::EmptyExpression);
            }
            sink.record(|| Step::SetAside(name.clone()));
            names.push(name);
            expr = rest;
        }

        let rpn = parse_with(expr, sink)?;
        let value = self.run_rpn(&rpn, sink)?;
        Ok((names, value))
    }

    /// Evaluates a pre-compiled RPN token slice on the value stack.
    ///
    /// # Errors
    ///
    /// Returns a typed [`ShuntError`] on stack faults, undefined variables,
    /// division by zero, or domain errors.
    pub fn eval_rpn(&self, rpn: &[Token]) -> Result<f64, ShuntError> {
        self.run_rpn(rpn, &mut ())
    }

    /// [`Self::eval_rpn`], reporting each push and operation to `sink`.
    fn run_rpn(&self, rpn: &[Token], sink: &mut impl Sink) -> Result<f64, ShuntError> {
        let mut stack: Vec<f64> = Vec::new();

        for token in rpn {
            match token {
                Token::Number(n) => {
                    sink.record(|| Step::Push {
                        token: token.clone(),
                        value: *n,
                    });
                    stack.push(*n);
                }
                Token::Identifier(name) => {
                    let val = self
                        .vars
                        .get(name)
                        .copied()
                        .ok_or_else(|| ShuntError::UndefinedValue(name.clone()))?;
                    sink.record(|| Step::Push {
                        token: token.clone(),
                        value: val,
                    });
                    stack.push(val);
                }
                Token::Op(Operator::UnaryMinus) => {
                    let val = pop_one(&mut stack, "unary minus")?;
                    stack.push(applied(token, &[val], Ok(-val), sink)?);
                }
                Token::Op(op) => {
                    let rhs = pop_one(&mut stack, "binary rhs")?;
                    let lhs = pop_one(&mut stack, "binary lhs")?;
                    let res = apply_binary(*op, lhs, rhs);
                    stack.push(applied(token, &[lhs, rhs], res, sink)?);
                }
                Token::Func(func) => {
                    let arg = pop_one(&mut stack, "function arg")?;
                    let res = apply_func(*func, arg);
                    stack.push(applied(token, &[arg], res, sink)?);
                }
                Token::Assign | Token::LeftParen | Token::RightParen => {
                    return Err(ShuntError::InvalidToken(format!("{token:?}")));
                }
            }
        }

        match stack.len() {
            0 => Err(ShuntError::EmptyExpression),
            1 => stack
                .pop()
                .ok_or_else(|| ShuntError::StackUnderflow(String::from("final pop"))),
            n => Err(ShuntError::TrailingValues(n)),
        }
    }
}

/// Reports an operation, whether or not it worked, and passes its result on.
fn applied(
    token: &Token,
    operands: &[f64],
    result: Result<f64, ShuntError>,
    sink: &mut impl Sink,
) -> Result<f64, ShuntError> {
    sink.record(|| Step::Apply {
        token: token.clone(),
        operands: operands.to_vec(),
        value: result.as_ref().ok().copied(),
    });
    result
}

fn pop_one(stack: &mut Vec<f64>, ctx: &str) -> Result<f64, ShuntError> {
    stack
        .pop()
        .ok_or_else(|| ShuntError::StackUnderflow(String::from(ctx)))
}

/// 2^63: the first magnitude an `i64` cannot hold. `-2^63` itself is still in range.
const I64_BOUND: f64 = 9_223_372_036_854_775_808.0;

fn exact_i64(value: f64, op_name: &str) -> Result<i64, ShuntError> {
    if !value.is_finite() || value.fract() != 0.0 {
        return Err(ShuntError::IntegerRequired(String::from(op_name)));
    }
    if !(-I64_BOUND..I64_BOUND).contains(&value) {
        return Err(ShuntError::DomainError(format!(
            "{op_name} operand out of i64 range"
        )));
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok(value as i64)
}

/// Validates a shift count: an integer in `0..=63`, so the shift can never wrap.
fn shift_count(value: f64, op_name: &str) -> Result<u32, ShuntError> {
    u32::try_from(exact_i64(value, op_name)?)
        .ok()
        .filter(|count| *count < i64::BITS)
        .ok_or_else(|| ShuntError::DomainError(format!("{op_name} count must be in 0..=63")))
}

/// Converts an integer result back to the VM's `f64` value type.
// ponytail: magnitudes above 2^53 round to the nearest float; switch the VM to an
// int/float value enum if exact 64-bit bitwise results are ever needed.
#[allow(clippy::cast_precision_loss)]
const fn int_to_f64(value: i64) -> f64 {
    value as f64
}

fn apply_binary(op: Operator, lhs: f64, rhs: f64) -> Result<f64, ShuntError> {
    let out = match op {
        Operator::Add => lhs + rhs,
        Operator::Subtract => lhs - rhs,
        Operator::Multiply => lhs * rhs,
        Operator::Divide => {
            if rhs == 0.0 {
                return Err(ShuntError::DivisionByZero);
            }
            lhs / rhs
        }
        Operator::Modulo => {
            if rhs == 0.0 {
                return Err(ShuntError::DivisionByZero);
            }
            lhs % rhs
        }
        Operator::Power => lhs.powf(rhs),
        Operator::UnaryMinus => -lhs,
        Operator::BitwiseAnd => {
            let a = exact_i64(lhs, "&")?;
            let b = exact_i64(rhs, "&")?;
            int_to_f64(a & b)
        }
        Operator::BitwiseOr => {
            let a = exact_i64(lhs, "|")?;
            let b = exact_i64(rhs, "|")?;
            int_to_f64(a | b)
        }
        Operator::BitwiseXor => {
            let a = exact_i64(lhs, "xor")?;
            let b = exact_i64(rhs, "xor")?;
            int_to_f64(a ^ b)
        }
        Operator::ShiftLeft => {
            let a = exact_i64(lhs, "<<")?;
            int_to_f64(a.wrapping_shl(shift_count(rhs, "<<")?))
        }
        Operator::ShiftRight => {
            let a = exact_i64(lhs, ">>")?;
            int_to_f64(a.wrapping_shr(shift_count(rhs, ">>")?))
        }
    };

    if !out.is_finite() {
        return Err(ShuntError::DomainError(String::from("non-finite result")));
    }
    Ok(out)
}

fn apply_func(func: Function, arg: f64) -> Result<f64, ShuntError> {
    let out = match func {
        Function::Sin => arg.sin(),
        Function::Cos => arg.cos(),
        Function::Abs => arg.abs(),
        Function::Sqrt => {
            if arg < 0.0 {
                return Err(ShuntError::DomainError(String::from(
                    "sqrt of negative number",
                )));
            }
            arg.sqrt()
        }
        Function::Log => {
            if arg <= 0.0 {
                return Err(ShuntError::DomainError(String::from(
                    "log requires positive input",
                )));
            }
            arg.ln()
        }
        Function::Fact => {
            let n = u32::try_from(exact_i64(arg, "fact")?)
                .ok()
                .filter(|n| *n <= 20)
                .ok_or_else(|| {
                    ShuntError::DomainError(String::from("fact supports integers 0..=20"))
                })?;
            // Every factorial up to 20! is exactly representable in an f64.
            (2..=n).map(f64::from).product()
        }
    };

    if !out.is_finite() {
        return Err(ShuntError::DomainError(String::from(
            "function result not finite",
        )));
    }
    Ok(out)
}
