//! Converts infix tokens into postfix (RPN) order using a `Vec` operator stack.

use crate::{
    error::ShuntError,
    token::{Operator, Token},
    trace::{Sink, Step},
};

/// Converts an infix token slice into Reverse Polish Notation (RPN).
///
/// # Errors
///
/// Returns [`ShuntError::MismatchedParenthesis`] on unclosed `(` or stray `)`,
/// or [`ShuntError::InvalidToken`] if an unexpected assignment token appears inside
/// the expression stream.
pub fn parse(tokens: &[Token]) -> Result<Vec<Token>, ShuntError> {
    parse_with(tokens, &mut ())
}

/// Moves a token that just left the operator stack to the output.
fn release(output: &mut Vec<Token>, token: Token, by: Option<&Token>, sink: &mut impl Sink) {
    sink.record(|| Step::Release {
        token: token.clone(),
        by: by.cloned(),
    });
    output.push(token);
}

/// [`parse`], reporting each move to `sink`.
pub(crate) fn parse_with(tokens: &[Token], sink: &mut impl Sink) -> Result<Vec<Token>, ShuntError> {
    let mut output: Vec<Token> = Vec::new();
    let mut op_stack: Vec<Token> = Vec::new();

    for token in tokens {
        match token {
            Token::Number(_) | Token::Identifier(_) => {
                sink.record(|| Step::Through(token.clone()));
                output.push(token.clone());
            }
            Token::Func(_) | Token::LeftParen => {
                sink.record(|| Step::Hold(token.clone()));
                op_stack.push(token.clone());
            }
            Token::RightParen => {
                let mut found_left_paren = false;
                while let Some(top) = op_stack.pop() {
                    if matches!(top, Token::LeftParen) {
                        found_left_paren = true;
                        break;
                    }
                    release(&mut output, top, Some(token), sink);
                }

                if !found_left_paren {
                    return Err(ShuntError::MismatchedParenthesis);
                }

                sink.record(|| Step::CloseGroup);

                if matches!(op_stack.last(), Some(Token::Func(_))) {
                    if let Some(func_tok) = op_stack.pop() {
                        release(&mut output, func_tok, Some(token), sink);
                    }
                }
            }
            Token::Op(curr_op) => {
                while let Some(top) = op_stack.last() {
                    match top {
                        // A minus sign starts the function's argument, so the function must wait.
                        Token::Func(_) if *curr_op != Operator::UnaryMinus => {
                            if let Some(func_tok) = op_stack.pop() {
                                release(&mut output, func_tok, Some(token), sink);
                            }
                        }
                        Token::Op(prev_op) => {
                            let should_pop = prev_op.precedence() > curr_op.precedence()
                                || (prev_op.precedence() == curr_op.precedence()
                                    && !curr_op.is_right_associative());

                            if should_pop {
                                if let Some(prev_tok) = op_stack.pop() {
                                    release(&mut output, prev_tok, Some(token), sink);
                                }
                            } else {
                                break;
                            }
                        }
                        _ => break,
                    }
                }

                sink.record(|| Step::Hold(token.clone()));
                op_stack.push(token.clone());
            }
            Token::Assign => {
                return Err(ShuntError::InvalidToken(String::from("=")));
            }
        }
    }

    while let Some(top) = op_stack.pop() {
        if matches!(top, Token::LeftParen | Token::RightParen) {
            return Err(ShuntError::MismatchedParenthesis);
        }
        release(&mut output, top, None, sink);
    }

    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::Function;

    #[test]
    fn parses_precedence_and_parentheses() {
        let infix = vec![
            Token::Number(3.0),
            Token::Op(Operator::Add),
            Token::Number(4.0),
            Token::Op(Operator::Multiply),
            Token::Number(2.0),
        ];

        assert_eq!(
            parse(&infix),
            Ok(vec![
                Token::Number(3.0),
                Token::Number(4.0),
                Token::Number(2.0),
                Token::Op(Operator::Multiply),
                Token::Op(Operator::Add),
            ])
        );
    }

    #[test]
    fn preserves_right_associativity_for_power() {
        let infix = vec![
            Token::Number(2.0),
            Token::Op(Operator::Power),
            Token::Number(3.0),
            Token::Op(Operator::Power),
            Token::Number(2.0),
        ];

        assert_eq!(
            parse(&infix),
            Ok(vec![
                Token::Number(2.0),
                Token::Number(3.0),
                Token::Number(2.0),
                Token::Op(Operator::Power),
                Token::Op(Operator::Power),
            ])
        );
    }

    #[test]
    fn handles_function_calls_inside_parens() {
        let infix = vec![
            Token::Func(Function::Sqrt),
            Token::LeftParen,
            Token::Number(16.0),
            Token::RightParen,
        ];

        assert_eq!(
            parse(&infix),
            Ok(vec![Token::Number(16.0), Token::Func(Function::Sqrt)]),
        );
    }

    #[test]
    fn negates_the_argument_of_a_function_without_parentheses() {
        // sin -1 + 2
        let infix = vec![
            Token::Func(Function::Sin),
            Token::Op(Operator::UnaryMinus),
            Token::Number(1.0),
            Token::Op(Operator::Add),
            Token::Number(2.0),
        ];

        assert_eq!(
            parse(&infix),
            Ok(vec![
                Token::Number(1.0),
                Token::Op(Operator::UnaryMinus),
                Token::Func(Function::Sin),
                Token::Number(2.0),
                Token::Op(Operator::Add),
            ])
        );
    }

    #[test]
    fn rejects_mismatched_parentheses() {
        let unclosed = vec![
            Token::LeftParen,
            Token::Number(1.0),
            Token::Op(Operator::Add),
        ];
        let stray_close = vec![Token::Number(1.0), Token::RightParen];

        assert_eq!(parse(&unclosed), Err(ShuntError::MismatchedParenthesis));
        assert_eq!(parse(&stray_close), Err(ShuntError::MismatchedParenthesis));
    }
}
