//! End-to-end tests driving the full lex, parse and evaluate pipeline through the public API.

use shuntvm::error::ShuntError;
use shuntvm::eval_str;
use shuntvm::lexer::tokenize;
use shuntvm::vm::Engine;

#[test]
fn end_to_end_precedence_and_power_associativity() -> Result<(), ShuntError> {
    let val = eval_str("3 + 4 * 2 / (1 - 5) ^ 2 ^ 3")?;
    assert!((val - 3.000_122_070_312_5).abs() < 1e-12);
    Ok(())
}

#[test]
fn end_to_end_unary_minus_and_parens() {
    assert_eq!(eval_str("-5 + 3 * -2 - (-4)"), Ok(-7.0));
}

#[test]
fn end_to_end_bases_and_bitwise() {
    assert_eq!(eval_str("0b1010 & 0x0F | (1 << 4)"), Ok(26.0));
}

#[test]
fn end_to_end_variables_and_ans() -> Result<(), ShuntError> {
    let mut engine = Engine::new();
    let r_tokens = tokenize("r = 5")?;
    assert_eq!(engine.eval_tokens(&r_tokens), Ok(5.0));

    let area_tokens = tokenize("pi * r ^ 2")?;
    let area = engine.eval_tokens(&area_tokens)?;
    let expected = std::f64::consts::PI * 25.0;
    assert!((area - expected).abs() < 1e-12);
    Ok(())
}

#[test]
fn end_to_end_functions_and_factorial() {
    assert_eq!(eval_str("fact(5) + sqrt(16)"), Ok(124.0));
    assert_eq!(eval_str("abs -3 + 1"), Ok(4.0));
    assert_eq!(eval_str("10 * abs -3"), Ok(30.0));
    assert_eq!(eval_str("abs -3"), eval_str("abs(-3)"));
}

#[test]
fn errors_are_typed_and_non_panicking() {
    assert_eq!(eval_str("10 / (5 - 5)"), Err(ShuntError::DivisionByZero));
    assert_eq!(eval_str(""), Err(ShuntError::EmptyExpression));
    assert_eq!(
        eval_str("((3 + 4) * 2"),
        Err(ShuntError::MismatchedParenthesis)
    );
    assert!(matches!(
        eval_str("5 + * 3"),
        Err(ShuntError::StackUnderflow(_))
    ));
    assert_eq!(eval_str("5 5 + 3"), Err(ShuntError::TrailingValues(2)));
    assert!(matches!(
        eval_str("3.14.15"),
        Err(ShuntError::MalformedNumber(_))
    ));
    assert!(matches!(
        eval_str("sqrt(-16)"),
        Err(ShuntError::DomainError(_))
    ));
    assert!(matches!(
        eval_str("3.5 & 2"),
        Err(ShuntError::IntegerRequired(_))
    ));
    assert!(matches!(
        eval_str("1 << 64"),
        Err(ShuntError::DomainError(_))
    ));
    assert!(matches!(
        eval_str("1 >> -1"),
        Err(ShuntError::DomainError(_))
    ));
    assert_eq!(eval_str("1 << 62"), Ok(4_611_686_018_427_387_904.0));
    assert_eq!(
        eval_str("pi = 3"),
        Err(ShuntError::ConstantAssignment(String::from("pi")))
    );
    assert!(matches!(
        eval_str("missing_var + 1"),
        Err(ShuntError::UndefinedValue(_))
    ));
}

#[test]
fn chained_assignment_sets_every_name_and_never_overflows() -> Result<(), ShuntError> {
    let mut engine = Engine::new();
    assert_eq!(engine.eval("a = b = 2 + 3"), Ok(5.0));
    assert_eq!(engine.eval("a * b"), Ok(25.0));
    let long_chain = "x = ".repeat(200_000) + "1";
    assert!((engine.eval(&long_chain)? - 1.0).abs() < f64::EPSILON);
    Ok(())
}
