//! Lexical analyzer for converting raw expression strings into typed tokens.

use std::iter::Peekable;
use std::str::CharIndices;

use crate::error::ShuntError;
use crate::token::{Function, Operator, Token};
use crate::trace::{Sink, Step};

/// Tracks the syntactic role of the previously emitted token so `-` can be
/// disambiguated between unary negation and binary subtraction without borrowing
/// from `tokens`.
#[derive(Debug, Clone, PartialEq)]
enum PrevKind {
    None,
    Operand,
    Operator,
    OpenParen,
    Assign,
}

/// Tokenizes a raw expression string into a vector of infix [`Token`]s.
///
/// # Errors
///
/// Returns a typed [`ShuntError`] on empty input, unrecognized characters,
/// malformed numeric literals, or partial multi-character operators.
pub fn tokenize(input: &str) -> Result<Vec<Token>, ShuntError> {
    tokenize_with(input, &mut ())
}

/// [`tokenize`], reporting each token to `sink`.
pub(crate) fn tokenize_with(input: &str, sink: &mut impl Sink) -> Result<Vec<Token>, ShuntError> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut chars = input.char_indices().peekable();
    let mut prev_kind = PrevKind::None;

    while let Some(&(idx, ch)) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }

        if ch.is_ascii_digit() || ch == '.' {
            let num = scan_number(&mut chars, ch)?;
            tokens.push(Token::Number(num));
            prev_kind = PrevKind::Operand;
        } else if ch.is_alphabetic() || ch == '_' {
            let tok = scan_word(&mut chars);
            prev_kind = if matches!(tok, Token::Func(_) | Token::Op(_)) {
                PrevKind::Operator
            } else {
                PrevKind::Operand
            };
            tokens.push(tok);
        } else if ch == '-' {
            chars.next();
            let op = match prev_kind {
                PrevKind::None | PrevKind::Operator | PrevKind::OpenParen | PrevKind::Assign => {
                    Operator::UnaryMinus
                }
                PrevKind::Operand => Operator::Subtract,
            };
            tokens.push(Token::Op(op));
            prev_kind = PrevKind::Operator;
        } else if matches!(ch, '<' | '>' | '*') {
            let op = scan_multi_char_op(&mut chars, ch, idx)?;
            tokens.push(Token::Op(op));
            prev_kind = PrevKind::Operator;
        } else {
            let (tok, next_kind) = scan_single_char(&mut chars, ch)?;
            tokens.push(tok);
            prev_kind = next_kind;
        }

        if let Some(token) = tokens.last() {
            let end = chars.peek().map_or(input.len(), |&(next, _)| next);
            sink.record(|| Step::Lex {
                token: token.clone(),
                span: idx..end,
            });
        }
    }

    if tokens.is_empty() {
        return Err(ShuntError::EmptyExpression);
    }

    Ok(tokens)
}

/// Scans a hexadecimal (`0x`), binary (`0b`), or decimal/floating-point literal.
fn scan_number(chars: &mut Peekable<CharIndices<'_>>, first: char) -> Result<f64, ShuntError> {
    if first == '0' {
        chars.next();
        if let Some(&(_, prefix)) = chars.peek() {
            if matches!(prefix, 'x' | 'X') {
                chars.next();
                return scan_radix_number(chars, 16, "0x");
            }
            if matches!(prefix, 'b' | 'B') {
                chars.next();
                return scan_radix_number(chars, 2, "0b");
            }
        }
        return scan_decimal_number(chars, String::from("0"), 0, 1);
    }

    scan_decimal_number(chars, String::new(), 0, 0)
}

/// Scans digits in base 2 or base 16 after consuming the prefix.
fn scan_radix_number(
    chars: &mut Peekable<CharIndices<'_>>,
    radix: u32,
    prefix: &str,
) -> Result<f64, ShuntError> {
    let mut digits = String::new();

    while let Some(&(_, ch)) = chars.peek() {
        let is_valid = match radix {
            16 => ch.is_ascii_hexdigit(),
            2 => matches!(ch, '0' | '1'),
            _ => false,
        };

        if is_valid {
            digits.push(ch);
            chars.next();
        } else if ch == '_' {
            chars.next();
        } else {
            break;
        }
    }

    if digits.is_empty() {
        return Err(ShuntError::MalformedNumber(prefix.to_owned()));
    }

    // Reject trailing alphanumeric chars or dots (e.g., `0b102` or `0xFFg`).
    if let Some(&(_, next)) = chars.peek() {
        if next.is_alphanumeric() || next == '.' {
            let mut bad = format!("{prefix}{digits}");
            bad.push(next);
            return Err(ShuntError::MalformedNumber(bad));
        }
    }

    let parsed = i64::from_str_radix(&digits, radix)
        .map_err(|_| ShuntError::MalformedNumber(format!("{prefix}{digits}")))?;

    #[allow(clippy::cast_precision_loss)]
    let value = parsed as f64;
    Ok(value)
}

/// Scans a base-10 integer or floating-point literal.
fn scan_decimal_number(
    chars: &mut Peekable<CharIndices<'_>>,
    mut buf: String,
    mut dot_count: usize,
    mut digit_count: usize,
) -> Result<f64, ShuntError> {
    while let Some(&(_, ch)) = chars.peek() {
        if ch.is_ascii_digit() {
            buf.push(ch);
            digit_count += 1;
            chars.next();
        } else if ch == '.' {
            dot_count += 1;
            buf.push(ch);
            chars.next();
            if dot_count > 1 {
                return Err(ShuntError::MalformedNumber(buf));
            }
        } else {
            break;
        }
    }

    if digit_count == 0 {
        return Err(ShuntError::MalformedNumber(buf));
    }

    // Reject adjacent identifier characters (e.g., `2x`).
    if let Some(&(_, next)) = chars.peek() {
        if next.is_alphabetic() || next == '_' {
            buf.push(next);
            return Err(ShuntError::MalformedNumber(buf));
        }
    }

    let value = buf
        .parse::<f64>()
        .map_err(|_| ShuntError::MalformedNumber(buf.clone()))?;

    if !value.is_finite() {
        return Err(ShuntError::MalformedNumber(buf));
    }

    Ok(value)
}

/// Greedily consumes `[a-zA-Z0-9_]+` and resolves built-in functions and the `xor` keyword vs. identifiers.
fn scan_word(chars: &mut Peekable<CharIndices<'_>>) -> Token {
    let mut word = String::new();

    while let Some(&(_, ch)) = chars.peek() {
        if ch.is_alphanumeric() || ch == '_' {
            word.push(ch);
            chars.next();
        } else {
            break;
        }
    }

    match word.as_str() {
        "sin" => Token::Func(Function::Sin),
        "cos" => Token::Func(Function::Cos),
        "sqrt" => Token::Func(Function::Sqrt),
        "abs" => Token::Func(Function::Abs),
        "log" => Token::Func(Function::Log),
        "fact" => Token::Func(Function::Fact),
        "xor" => Token::Op(Operator::BitwiseXor),
        _ => Token::Identifier(word),
    }
}

/// Scans `<<`, `>>`, `**`, or single `*`.
fn scan_multi_char_op(
    chars: &mut Peekable<CharIndices<'_>>,
    first: char,
    idx: usize,
) -> Result<Operator, ShuntError> {
    chars.next();

    match (first, chars.peek().map(|&(_, c)| c)) {
        ('<', Some('<')) => {
            chars.next();
            Ok(Operator::ShiftLeft)
        }
        ('>', Some('>')) => {
            chars.next();
            Ok(Operator::ShiftRight)
        }
        ('*', Some('*')) => {
            chars.next();
            Ok(Operator::Power)
        }
        ('*', _) => Ok(Operator::Multiply),
        _ => Err(ShuntError::InvalidToken(format!("{first} at byte {idx}"))),
    }
}

/// Scans single-character operators, assignment, and parentheses.
fn scan_single_char(
    chars: &mut Peekable<CharIndices<'_>>,
    ch: char,
) -> Result<(Token, PrevKind), ShuntError> {
    chars.next();

    match ch {
        '+' => Ok((Token::Op(Operator::Add), PrevKind::Operator)),
        '/' => Ok((Token::Op(Operator::Divide), PrevKind::Operator)),
        '%' => Ok((Token::Op(Operator::Modulo), PrevKind::Operator)),
        '&' => Ok((Token::Op(Operator::BitwiseAnd), PrevKind::Operator)),
        '|' => Ok((Token::Op(Operator::BitwiseOr), PrevKind::Operator)),
        '^' => Ok((Token::Op(Operator::Power), PrevKind::Operator)),
        '=' => Ok((Token::Assign, PrevKind::Assign)),
        '(' => Ok((Token::LeftParen, PrevKind::OpenParen)),
        ')' => Ok((Token::RightParen, PrevKind::Operand)),
        _ => Err(ShuntError::InvalidToken(ch.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_basic_arithmetic_with_whitespace() {
        let result = tokenize("  3 + 4 * 2 ");
        assert_eq!(
            result,
            Ok(vec![
                Token::Number(3.0),
                Token::Op(Operator::Add),
                Token::Number(4.0),
                Token::Op(Operator::Multiply),
                Token::Number(2.0),
            ])
        );
    }

    #[test]
    fn tokenizes_hex_and_binary_literals() {
        let result = tokenize("0xFF + 0b1010");
        assert_eq!(
            result,
            Ok(vec![
                Token::Number(255.0),
                Token::Op(Operator::Add),
                Token::Number(10.0),
            ])
        );
    }

    #[test]
    fn tokenizes_leading_and_trailing_decimals() {
        let result = tokenize(".5 + 5.");
        assert_eq!(
            result,
            Ok(vec![
                Token::Number(0.5),
                Token::Op(Operator::Add),
                Token::Number(5.0),
            ])
        );
    }

    #[test]
    fn disambiguates_unary_and_binary_minus() {
        let result = tokenize("-5 - -3 * (-2)");
        assert_eq!(
            result,
            Ok(vec![
                Token::Op(Operator::UnaryMinus),
                Token::Number(5.0),
                Token::Op(Operator::Subtract),
                Token::Op(Operator::UnaryMinus),
                Token::Number(3.0),
                Token::Op(Operator::Multiply),
                Token::LeftParen,
                Token::Op(Operator::UnaryMinus),
                Token::Number(2.0),
                Token::RightParen,
            ])
        );
    }

    #[test]
    fn tokenizes_functions_and_identifiers_without_prefix_collision() {
        let result = tokenize("sin(sine_wave) + sqrt(16)");
        assert_eq!(
            result,
            Ok(vec![
                Token::Func(Function::Sin),
                Token::LeftParen,
                Token::Identifier(String::from("sine_wave")),
                Token::RightParen,
                Token::Op(Operator::Add),
                Token::Func(Function::Sqrt),
                Token::LeftParen,
                Token::Number(16.0),
                Token::RightParen,
            ])
        );
    }

    #[test]
    fn tokenizes_two_char_operators() {
        let result = tokenize("1 << 4 >> 1 ** 2");
        assert_eq!(
            result,
            Ok(vec![
                Token::Number(1.0),
                Token::Op(Operator::ShiftLeft),
                Token::Number(4.0),
                Token::Op(Operator::ShiftRight),
                Token::Number(1.0),
                Token::Op(Operator::Power),
                Token::Number(2.0),
            ])
        );
    }

    #[test]
    fn caret_is_power_and_xor_is_a_keyword() {
        let result = tokenize("2 ^ 3 xor -1");
        assert_eq!(
            result,
            Ok(vec![
                Token::Number(2.0),
                Token::Op(Operator::Power),
                Token::Number(3.0),
                Token::Op(Operator::BitwiseXor),
                Token::Op(Operator::UnaryMinus),
                Token::Number(1.0),
            ])
        );
    }

    #[test]
    fn tokenizes_variable_assignment() {
        let result = tokenize("radius = 5");
        assert_eq!(
            result,
            Ok(vec![
                Token::Identifier(String::from("radius")),
                Token::Assign,
                Token::Number(5.0),
            ])
        );
    }

    #[test]
    fn rejects_empty_and_whitespace_input() {
        assert_eq!(tokenize(""), Err(ShuntError::EmptyExpression));
        assert_eq!(tokenize("   \t\n "), Err(ShuntError::EmptyExpression));
    }

    #[test]
    fn rejects_malformed_numbers() {
        assert!(matches!(
            tokenize("3.14.15"),
            Err(ShuntError::MalformedNumber(_))
        ));
        assert!(matches!(tokenize("."), Err(ShuntError::MalformedNumber(_))));
        assert!(matches!(
            tokenize("0x"),
            Err(ShuntError::MalformedNumber(_))
        ));
        assert!(matches!(
            tokenize("0b102"),
            Err(ShuntError::MalformedNumber(_))
        ));
        assert!(matches!(
            tokenize("2x"),
            Err(ShuntError::MalformedNumber(_))
        ));
    }

    #[test]
    fn rejects_invalid_and_partial_operators() {
        assert!(matches!(
            tokenize("3 + @"),
            Err(ShuntError::InvalidToken(_))
        ));
        assert!(matches!(
            tokenize("5 < 3"),
            Err(ShuntError::InvalidToken(_))
        ));
        assert!(matches!(
            tokenize("5 > 3"),
            Err(ShuntError::InvalidToken(_))
        ));
    }
}
