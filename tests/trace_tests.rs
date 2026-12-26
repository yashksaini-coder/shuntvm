//! Tries to catch `Engine::trace` disagreeing with the evaluation it claims to record.

use std::time::{Duration, Instant};

use shuntvm::lexer::tokenize;
use shuntvm::parser::parse;
use shuntvm::token::{Operator, Token};
use shuntvm::{Engine, ShuntError, Step, Trace};

/// A result that compares floats by bits, so `-0.0`, `0.0` and NaN are told apart.
fn bits(result: Result<f64, ShuntError>) -> Result<u64, ShuntError> {
    result.map(f64::to_bits)
}

fn all_bits(values: &[f64]) -> Vec<u64> {
    values.iter().copied().map(f64::to_bits).collect()
}

/// Traces `src`, checks every step against independent replays, then evaluates it for real.
fn check(engine: &mut Engine, src: &str) -> Trace {
    let mut control = engine.clone();
    let trace = engine.trace(src);
    let expected = bits(control.eval(src));
    assert_eq!(bits(trace.result.clone()), expected, "{src}");
    check_steps(engine, src, &trace);
    // Had the trace touched a variable, the engine and its untraced clone would now differ.
    assert_eq!(bits(engine.eval(src)), expected, "{src}");
    for later in ["ans", "x", "a"] {
        assert_eq!(bits(engine.eval(later)), bits(control.eval(later)), "{src}");
    }
    trace
}

/// Checks the phases in the order they must appear: lexer, assignments, parser, VM.
fn check_steps(engine: &Engine, src: &str, trace: &Trace) {
    let (tokens, steps) = check_lexer(src, &trace.steps);
    let Ok(infix) = tokenize(src) else {
        assert!(steps.is_empty(), "steps after a lexer error: {src}");
        return;
    };
    assert_eq!(tokens, infix, "{src}");

    let mut expr = infix.as_slice();
    let mut steps = steps;
    while let [Step::SetAside(name), rest @ ..] = steps {
        assert_eq!(expr.first(), Some(&Token::Identifier(name.clone())));
        assert_eq!(expr.get(1), Some(&Token::Assign), "{src}");
        expr = &expr[2..];
        steps = rest;
    }
    if let [Token::Identifier(name), Token::Assign, rest @ ..] = expr {
        let refused = match &trace.result {
            Err(ShuntError::ConstantAssignment(constant)) => constant == name,
            Err(ShuntError::EmptyExpression) => rest.is_empty(),
            _ => false,
        };
        assert!(
            refused && steps.is_empty(),
            "assignment not set aside: {src}"
        );
        return;
    }

    let (output, held, steps) = check_parser(src, expr, steps);
    match parse(expr) {
        Ok(rpn) => {
            assert_eq!(output, rpn, "{src}");
            assert!(held.is_empty(), "{src}");
            check_vm(engine, src, &rpn, steps, &trace.result);
        }
        Err(err) => {
            assert!(steps.is_empty(), "steps after a parser error: {src}");
            assert_eq!(trace.result, Err(err), "{src}");
        }
    }
}

/// Checks the leading `Lex` steps against the source. Returns their tokens and the other steps.
fn check_lexer<'t>(src: &str, steps: &'t [Step]) -> (Vec<Token>, &'t [Step]) {
    let mut tokens = Vec::new();
    let mut end = 0;
    let mut rest = steps;
    while let [Step::Lex { token, span }, tail @ ..] = rest {
        // `get` is `None` if a span overlaps the last one or splits a character.
        let gap = src.get(end..span.start);
        assert!(gap.is_some_and(|gap| gap.trim().is_empty()), "{src}");
        let text = src.get(span.clone()).unwrap_or_default();
        if *token == Token::Op(Operator::Subtract) {
            assert_eq!(text, "-", "{src}");
        } else {
            assert_eq!(text, text.trim(), "{src}");
            assert_eq!(tokenize(text), Ok(vec![token.clone()]), "{src}");
        }
        tokens.push(token.clone());
        end = span.end;
        rest = tail;
    }
    if tokenize(src).is_ok() {
        let gap = src.get(end..);
        assert!(gap.is_some_and(|gap| gap.trim().is_empty()), "{src}");
    } else if !tokens.is_empty() {
        assert_eq!(tokenize(&src[..end]).as_ref(), Ok(&tokens), "{src}");
    }
    (tokens, rest)
}

/// Replays the parser steps against the infix tokens they consume.
/// Returns the output, what is left on the operator stack, and the VM steps.
fn check_parser<'t>(
    src: &str,
    infix: &[Token],
    steps: &'t [Step],
) -> (Vec<Token>, Vec<Token>, &'t [Step]) {
    let (mut output, mut held) = (Vec::new(), Vec::new());
    let mut input = infix.iter();
    let mut closed = false;
    let mut rest = steps;
    while let [step, tail @ ..] = rest {
        match step {
            Step::Through(token) => {
                assert_eq!(input.next(), Some(token), "{src}");
                output.push(token.clone());
            }
            Step::Hold(token) => {
                assert_eq!(input.next(), Some(token), "{src}");
                held.push(token.clone());
            }
            Step::Release { token, by } => {
                // Just after a group closes, its function is released by the `)` already consumed.
                let cause = if closed && matches!(token, Token::Func(_)) {
                    Some(&Token::RightParen)
                } else {
                    input.as_slice().first()
                };
                assert_eq!(by.as_ref(), cause, "{src}");
                assert_eq!(held.pop().as_ref(), Some(token), "{src}");
                output.push(token.clone());
            }
            Step::CloseGroup => {
                assert_eq!(input.next(), Some(&Token::RightParen), "{src}");
                assert_eq!(held.pop(), Some(Token::LeftParen), "{src}");
            }
            _ => break,
        }
        closed = *step == Step::CloseGroup;
        rest = tail;
    }

    // Whatever stopped the parser is the next token, or an unclosed `(` at the end.
    match input.next() {
        None => assert!(
            matches!(held.last(), None | Some(Token::LeftParen)),
            "{src}"
        ),
        Some(Token::RightParen) => assert!(held.is_empty(), "{src}"),
        next => assert_eq!(next, Some(&Token::Assign), "{src}"),
    }
    (output, held, rest)
}

/// Replays the VM steps on a second stack, redoing each operation on its own.
fn check_vm(
    engine: &Engine,
    src: &str,
    rpn: &[Token],
    steps: &[Step],
    result: &Result<f64, ShuntError>,
) {
    let mut stack: Vec<f64> = Vec::new();
    let mut input = rpn.iter();
    for (left, step) in (0..steps.len()).rev().zip(steps) {
        match step {
            Step::Push { token, value } => {
                assert_eq!(input.next(), Some(token), "{src}");
                let alone = engine.eval_rpn(std::slice::from_ref(token));
                assert_eq!(bits(alone), Ok(value.to_bits()), "{src}");
                stack.push(*value);
            }
            Step::Apply {
                token,
                operands,
                value,
            } => {
                assert_eq!(input.next(), Some(token), "{src}");
                assert!(stack.len() >= operands.len(), "{src}");
                let popped = stack.split_off(stack.len() - operands.len());
                assert_eq!(all_bits(operands), all_bits(&popped), "{src}");

                let mut alone: Vec<Token> = popped.into_iter().map(Token::Number).collect();
                alone.push(token.clone());
                let redone = engine.eval_rpn(&alone);
                if let Some(value) = value {
                    assert_eq!(bits(redone), Ok(value.to_bits()), "{src}");
                    stack.push(*value);
                } else {
                    assert_eq!(left, 0, "steps after a failed operation: {src}");
                    assert_eq!(&redone, result, "{src}");
                    return;
                }
            }
            _ => assert_eq!(None, Some(step), "not a VM step: {src}"),
        }
    }

    // Without a failed operation, the first token with no step must explain the error.
    match (result, input.next()) {
        (Ok(value), None) => assert_eq!(all_bits(&stack), [value.to_bits()], "{src}"),
        (Err(ShuntError::EmptyExpression), None) => assert!(stack.is_empty(), "{src}"),
        (Err(ShuntError::TrailingValues(n)), None) => assert_eq!(stack.len(), *n, "{src}"),
        (Err(ShuntError::UndefinedValue(name)), Some(Token::Identifier(next))) => {
            assert_eq!(name, next, "{src}");
        }
        (Err(ShuntError::StackUnderflow(_)), Some(Token::Op(op))) => {
            let needed = if *op == Operator::UnaryMinus { 1 } else { 2 };
            assert!(stack.len() < needed, "{src}");
        }
        (Err(ShuntError::StackUnderflow(_)), Some(Token::Func(_))) => {
            assert!(stack.is_empty(), "{src}");
        }
        unexplained => assert_eq!(None, Some(unexplained), "{src}"),
    }
}

/// A fixed-seed xorshift generator.
struct Rng(u64);

impl Rng {
    const fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) % n
    }

    fn pick(&mut self, items: &[&'static str]) -> &'static str {
        let at = usize::try_from(self.below(items.len() as u64)).unwrap_or_default();
        items[at]
    }
}

const NUMBERS: &[&str] = &[
    "0", "1", "2", "3", "7", "20", "63", "64", "2.5", ".5", "5.", "0xFF", "0b10_1", "1e", "1000000",
];
const NAMES: &[&str] = &[
    "x",
    "a",
    "ans",
    "pi",
    "e",
    "\u{e9}t\u{e9}",
    "\u{53d8}\u{91cf}",
    "_b2",
    "sine",
    "nan",
    "inf",
    "nope",
];
const FUNCTIONS: &[&str] = &["sin", "cos", "sqrt", "abs", "log", "fact"];
const BINARY: &[&str] = &[
    "+", "-", "*", "/", "%", "^", "**", "&", "|", " xor ", "<<", ">>",
];
const SPACES: &[&str] = &["", "", "", " ", "  ", "\t", "\u{a0}", "\u{3000}"];
const GARBAGE: &[&str] = &[
    "(",
    ")",
    "(",
    ")",
    "=",
    "=",
    "-",
    "-",
    " ",
    "\u{2003}",
    "@",
    "<",
    ">",
    ".",
    "0x",
    "0b2",
    "1.2.3",
    "2x",
    "\u{1f600}",
    "e\u{301}",
    "\u{0}",
    "\u{663}",
    "0xFFFFFFFFFFFFFFFF",
];

/// Appends something shaped like a valid expression.
fn expression(rng: &mut Rng, depth: u32, out: &mut String) {
    out.push_str(rng.pick(SPACES));
    match rng.below(if depth == 0 { 4 } else { 12 }) {
        0..=2 => out.push_str(rng.pick(NUMBERS)),
        3 => out.push_str(rng.pick(NAMES)),
        4 => {
            for _ in 0..=rng.below(4) {
                out.push('-');
                out.push_str(rng.pick(SPACES));
            }
            expression(rng, depth - 1, out);
        }
        5 | 6 => {
            let nested = 1 + usize::from(rng.below(4) == 0);
            out.push_str(&"(".repeat(nested));
            expression(rng, depth - 1, out);
            out.push_str(&")".repeat(nested));
        }
        7 => {
            out.push_str(rng.pick(FUNCTIONS));
            out.push('(');
            expression(rng, depth - 1, out);
            out.push(')');
        }
        8 => {
            out.push_str(rng.pick(FUNCTIONS));
            out.push(' ');
            expression(rng, depth - 1, out);
        }
        _ => {
            expression(rng, depth - 1, out);
            out.push_str(rng.pick(BINARY));
            expression(rng, depth - 1, out);
        }
    }
    out.push_str(rng.pick(SPACES));
}

fn soup(rng: &mut Rng, out: &mut String) {
    for _ in 0..rng.below(12) {
        let kind = match rng.below(8) {
            0 | 1 => NUMBERS,
            2 => NAMES,
            3 => FUNCTIONS,
            4 | 5 => BINARY,
            _ => GARBAGE,
        };
        out.push_str(rng.pick(kind));
        out.push_str(rng.pick(SPACES));
    }
}

#[test]
fn generated_expressions_trace_exactly_what_eval_does() -> Result<(), ShuntError> {
    let mut rng = Rng(0x5EED_CAFE_F00D_1234);
    let mut fresh = Engine::new();
    fresh.eval("x = -0.0")?;
    // Not reachable from text, but the public token API can store them.
    for (name, value) in [("nan", f64::NAN), ("inf", f64::INFINITY)] {
        let name = Token::Identifier(name.to_owned());
        fresh.eval_tokens(&[name, Token::Assign, Token::Number(value)])?;
    }

    let (mut engine, mut values, mut errors) = (fresh.clone(), 0, 0);
    for round in 0..40_000 {
        if round % 50 == 0 {
            engine = fresh.clone();
        }
        let mut src = String::new();
        for _ in 0..rng.below(8).saturating_sub(4) {
            src.push_str(rng.pick(NAMES));
            src.push_str(rng.pick(SPACES));
            src.push('=');
        }
        if round % 2 == 0 {
            expression(&mut rng, 4, &mut src);
        } else {
            soup(&mut rng, &mut src);
        }
        if check(&mut engine, &src).result.is_ok() {
            values += 1;
        } else {
            errors += 1;
        }
    }
    // Guards against a generator that only ever exercises one side.
    assert!(values > 5_000 && errors > 5_000, "{values} / {errors}");
    Ok(())
}

#[test]
fn every_error_is_traced_up_to_where_it_happened() {
    let text = String::from;
    // Each source, its error, and how many steps come before it.
    let cases = [
        ("", ShuntError::EmptyExpression, 0),
        (" \u{3000}", ShuntError::EmptyExpression, 0),
        ("()", ShuntError::EmptyExpression, 4),
        ("a = b =", ShuntError::EmptyExpression, 5),
        ("1 + @", ShuntError::InvalidToken(text("@")), 2),
        (
            "\u{e9} < 2",
            ShuntError::InvalidToken(text("< at byte 3")),
            1,
        ),
        ("1 = 2", ShuntError::InvalidToken(text("=")), 4),
        ("1 + 0b102", ShuntError::MalformedNumber(text("0b102")), 2),
        ("(1 + 2", ShuntError::MismatchedParenthesis, 9),
        ("1 + 2)", ShuntError::MismatchedParenthesis, 8),
        ("1 +", ShuntError::StackUnderflow(text("binary lhs")), 6),
        ("-", ShuntError::StackUnderflow(text("unary minus")), 3),
        ("sin", ShuntError::StackUnderflow(text("function arg")), 3),
        ("5 5", ShuntError::TrailingValues(2), 6),
        ("1 / 0", ShuntError::DivisionByZero, 10),
        ("1 % (0)", ShuntError::DivisionByZero, 14),
        (
            "sqrt(-1)",
            ShuntError::DomainError(text("sqrt of negative number")),
            15,
        ),
        (
            "0 ^ -1",
            ShuntError::DomainError(text("non-finite result")),
            14,
        ),
        ("nope + 1", ShuntError::UndefinedValue(text("nope")), 7),
        ("1.5 & 1", ShuntError::IntegerRequired(text("&")), 10),
        ("a = pi = 3", ShuntError::ConstantAssignment(text("pi")), 6),
    ];
    for (src, error, steps) in cases {
        let trace = check(&mut Engine::new(), src);
        assert_eq!(trace.result, Err(error), "{src}");
        assert_eq!(trace.steps.len(), steps, "{src}: {:#?}", trace.steps);
    }
}

#[test]
fn long_inputs_trace_quickly_without_overflowing_the_stack() {
    const N: usize = 100_000;
    let inputs = [
        format!("{}1", "0 + ".repeat(N)),
        format!("{}1", "1 ^ ".repeat(N)),
        format!("{}1", "-".repeat(2 * N)),
        format!("{}1", "abs ".repeat(2 * N)),
        format!("{}1{}", "(".repeat(N), ")".repeat(N)),
        format!("{}1", "a = ".repeat(N)),
    ];
    for src in inputs {
        let start = Instant::now();
        let trace = Engine::new().trace(&src);
        // Takes well under a second; the slack is for a loaded machine. Quadratic work would not fit.
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(trace.result, Ok(1.0));
        check(&mut Engine::new(), &src);
    }
}
