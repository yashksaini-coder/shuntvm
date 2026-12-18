//! Stack-based virtual machine for evaluating Reverse Polish Notation (RPN) tokens.

use std::collections::HashMap;

use crate::error::ShuntError;
use crate::parser::parse;
use crate::token::{Function, Operator, Token};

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
        let mut vars = HashMap::new();
        vars.insert(String::from("pi"), std::f64::consts::PI);
        vars.insert(String::from("e"), std::f64::consts::E);
        vars.insert(String::from("ans"), 0.0);
        Self { vars }
    }

    /// Evaluates an infix token stream (supporting optional `ident = expr` assignment).
    ///
    /// # Errors
    ///
    /// Returns a typed [`ShuntError`] on parse failure, stack underflow,
    /// division by zero, domain violations, or invalid integer operands.
    pub fn eval_tokens(&mut self, tokens: &[Token]) -> Result<f64, ShuntError> {
        if let [Token::Identifier(name), Token::Assign, rest @ ..] = tokens {
            if rest.is_empty() {
                return Err(ShuntError::EmptyExpression);
            }
            let value = self.eval_tokens(rest)?;
            self.vars.insert(name.clone(), value);
            self.vars.insert(String::from("ans"), value);
            return Ok(value);
        }

        let rpn = parse(tokens)?;
        let value = self.eval_rpn(&rpn)?;
        self.vars.insert(String::from("ans"), value);
        Ok(value)
    }

    /// Evaluates a pre-compiled RPN token slice on the value stack.
    ///
    /// # Errors
    ///
    /// Returns a typed [`ShuntError`] on stack faults, undefined variables,
    /// division by zero, or domain errors.
    pub fn eval_rpn(&self, rpn: &[Token]) -> Result<f64, ShuntError> {
        let mut stack: Vec<f64> = Vec::new();

        for token in rpn {
            match token {
                Token::Number(n) => stack.push(*n),
                Token::Identifier(name) => {
                    let val = self
                        .vars
                        .get(name)
                        .copied()
                        .ok_or_else(|| ShuntError::UndefinedValue(name.clone()))?;
                    stack.push(val);
                }
                Token::Op(Operator::UnaryMinus) => {
                    let val = pop_one(&mut stack, "unary minus")?;
                    stack.push(-val);
                }
                Token::Op(op) => {
                    let rhs = pop_one(&mut stack, "binary rhs")?;
                    let lhs = pop_one(&mut stack, "binary lhs")?;
                    let res = apply_binary(*op, lhs, rhs)?;
                    stack.push(res);
                }
                Token::Func(func) => {
                    let arg = pop_one(&mut stack, "function arg")?;
                    let res = apply_func(func.clone(), arg)?;
                    stack.push(res);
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

fn pop_one(stack: &mut Vec<f64>, ctx: &str) -> Result<f64, ShuntError> {
    stack
        .pop()
        .ok_or_else(|| ShuntError::StackUnderflow(String::from(ctx)))
}

fn exact_i64(value: f64, op_name: &str) -> Result<i64, ShuntError> {
    if !value.is_finite() || value.fract() != 0.0 {
        return Err(ShuntError::IntegerRequired(String::from(op_name)));
    }
    if value < i64::MIN as f64 || value > i64::MAX as f64 {
        return Err(ShuntError::DomainError(format!(
            "{op_name} operand out of i64 range"
        )));
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok(value as i64)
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
            (a & b) as f64
        }
        Operator::BitwiseOr => {
            let a = exact_i64(lhs, "|")?;
            let b = exact_i64(rhs, "|")?;
            (a | b) as f64
        }
        Operator::BitwiseXor => {
            let a = exact_i64(lhs, "^")?;
            let b = exact_i64(rhs, "^")?;
            (a ^ b) as f64
        }
        Operator::ShiftLeft => {
            let a = exact_i64(lhs, "<<")?;
            let b = exact_i64(rhs, "<<")?;
            let shift = u32::try_from(b)
                .map_err(|_| ShuntError::DomainError(String::from("negative shift count")))?;
            a.wrapping_shl(shift) as f64
        }
        Operator::ShiftRight => {
            let a = exact_i64(lhs, ">>")?;
            let b = exact_i64(rhs, ">>")?;
            let shift = u32::try_from(b)
                .map_err(|_| ShuntError::DomainError(String::from("negative shift count")))?;
            a.wrapping_shr(shift) as f64
        }
    };

    if !out.is_finite() {
        return Err(ShuntError::DomainError(String::from(
            "non-finite result",
        )));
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
            let n = exact_i64(arg, "fact")?;
            if n < 0 || n > 20 {
                return Err(ShuntError::DomainError(String::from(
                    "fact supports integers 0..=20",
                )));
            }
            let mut acc: u64 = 1;
            for i in 2..=n as u64 {
                acc = acc.saturating_mul(i);
            }
            acc as f64
        }
    };

    if !out.is_finite() {
        return Err(ShuntError::DomainError(String::from(
            "function result not finite",
        )));
    }
    Ok(out)
}
