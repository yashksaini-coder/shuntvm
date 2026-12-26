//! The plain version: every step of a [`Trace`] as a table.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::io::{self, Write};
use std::iter::Peekable;
use std::slice::Iter;

use shuntvm::token::{Function, Operator, Token};
use shuntvm::{ShuntError, Step, Trace};

/// The widest a siding, output or stack cell gets. Keeps the text linear in the number of steps.
const MAX_CELL: usize = 32;
/// The longest label. Every `f64` in shortest form fits, so only names are ever cut.
const MAX_LABEL: usize = 24;

const PLAIN: &str = "";
const NUMBER: &str = "33";
const NAME: &str = "36";
// The basic colours have no orange: bold yellow keeps operators apart from numbers.
const OPERATOR: &str = "1;33";
const FAILURE: &str = "31";

/// Writes the parser and VM steps of `trace` as two tables. Does not write the result.
pub fn write(out: &mut dyn Write, trace: &Trace, color: bool) -> io::Result<()> {
    let mut steps = trace.steps.iter().peekable();
    let mut tokens = Vec::new();
    let mut names = Vec::new();
    while let Some(step) =
        steps.next_if(|step| matches!(step, Step::Lex { .. } | Step::SetAside(_)))
    {
        match step {
            Step::Lex { token, .. } => tokens.push(token),
            Step::SetAside(name) => names.push(name),
            _ => {}
        }
    }

    let mut sections = Vec::new();
    if !names.is_empty() {
        let mut line = Cell::new(color);
        line.add("set aside for now: ", PLAIN);
        line.join(names.iter().rev().map(|name| (shorten(name), NAME)), " = ");
        line.add(" =", PLAIN);
        sections.push(line.text + "\n");
    }

    let mut yard = Yard {
        steps,
        siding: Vec::new(),
        output: Vec::new(),
        rows: Vec::new(),
        color,
    };
    // Each name set aside took its `=` with it.
    yard.run(tokens.into_iter().skip(names.len() * 2), &trace.result);
    let columns = [("read", 3), ("siding", 5), ("output", 4), ("why", 0)];
    sections.extend(table("SHUNTING YARD", &columns, &yard.rows));

    let rows = stack_rows(yard.steps, &yard.output, &trace.result, color);
    sections.extend(table("STACK MACHINE", &[("run", 4), ("stack", 0)], &rows));

    out.write_all(sections.join("\n").as_bytes())
}

/// Text with its colour codes, and the width it has on screen.
struct Cell {
    text: String,
    width: usize,
    color: bool,
}

impl Cell {
    const fn new(color: bool) -> Self {
        Self {
            text: String::new(),
            width: 0,
            color,
        }
    }

    fn of(text: &str, code: &str, color: bool) -> Self {
        let mut cell = Self::new(color);
        cell.add(text, code);
        cell
    }

    fn add(&mut self, text: &str, code: &str) {
        // ponytail: counts a double-width character as one column, so such names shift their row;
        // fixing that needs a table of character widths.
        self.width += text.chars().count();
        if self.color && !code.is_empty() {
            self.text.extend(["\x1b[", code, "m", text, "\x1b[0m"]);
        } else {
            self.text.push_str(text);
        }
    }

    /// Adds as many items as fit, given last first, with a leading `…` if some are left out.
    fn join<S: AsRef<str>>(&mut self, items: impl Iterator<Item = (S, &'static str)>, gap: &str) {
        let mut room = MAX_CELL - 2;
        let mut shown = Vec::new();
        for (text, code) in items {
            let width = text.as_ref().chars().count() + gap.len();
            if width > room {
                self.add("… ", PLAIN);
                break;
            }
            room -= width;
            shown.push((text, code));
        }
        for (index, (text, code)) in shown.iter().rev().enumerate() {
            if index > 0 {
                self.add(gap, PLAIN);
            }
            self.add(text.as_ref(), code);
        }
    }
}

/// Lays out `rows` under a title and `(name, space after)` columns. `None` without rows.
fn table(title: &str, columns: &[(&str, usize)], rows: &[Vec<Cell>]) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let mut widths: Vec<usize> = columns.iter().map(|(name, _)| name.len()).collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = cell.width.max(*width);
        }
    }
    let header = columns
        .iter()
        .map(|(name, _)| Cell::of(name, PLAIN, false))
        .collect();

    let mut text = format!("{title}\n");
    for row in std::iter::once(&header).chain(rows) {
        // Held back until something follows, so that no line ends in spaces.
        let mut pad = 1;
        for ((cell, width), (_, gap)) in row.iter().zip(&widths).zip(columns) {
            if cell.width > 0 {
                text.extend(std::iter::repeat_n(' ', pad));
                text.push_str(&cell.text);
                pad = 0;
            }
            pad += width - cell.width + gap;
        }
        text.push('\n');
    }
    Some(text)
}

/// The parser's state, rebuilt from its steps.
struct Yard<'t> {
    steps: Peekable<Iter<'t, Step>>,
    siding: Vec<&'t Token>,
    output: Vec<(Cow<'t, str>, &'static str)>,
    rows: Vec<Vec<Cell>>,
    color: bool,
}

impl<'t> Yard<'t> {
    /// Adds a row for each token the parser read, then one for the end of the line.
    fn run(&mut self, tokens: impl Iterator<Item = &'t Token>, result: &Result<f64, ShuntError>) {
        for token in tokens {
            let why = match token {
                Token::Number(_) | Token::Identifier(_) => self.through(),
                Token::Func(_) | Token::LeftParen => self.hold(),
                Token::Op(op) => self.operator(*op),
                Token::RightParen => match self.close() {
                    Ok(why) => Some(why),
                    // The parser records no step for the `)` that stops it.
                    Err(left) if *result == Err(ShuntError::MismatchedParenthesis) => {
                        let left = if left.is_empty() {
                            String::new()
                        } else {
                            leave(&left) + ", but "
                        };
                        self.row(token, &format!("✗ {left}there is no ( to close"), FAILURE);
                        return;
                    }
                    Err(_) => None,
                },
                Token::Assign => {
                    // Nor for a `=` in the wrong place. The lexer accepts every `=`.
                    if *result == Err(ShuntError::InvalidToken(String::from("="))) {
                        self.row(token, "✗ = only works after a name at the start", FAILURE);
                    }
                    return;
                }
            };
            let Some(why) = why else { return };
            self.row(token, &why, PLAIN);
        }
        if !self.rows.is_empty() {
            self.end();
        }
    }

    fn row(&mut self, token: &Token, why: &str, code: &str) {
        let read = Cell::of(&label(token), ink(token), self.color);
        self.push_row(read, why, code);
    }

    fn push_row(&mut self, read: Cell, why: &str, code: &str) {
        let mut siding = Cell::new(self.color);
        let waiting = self.siding.iter().rev();
        siding.join(waiting.map(|token| (label(token), ink(token))), " ");
        let mut output = Cell::new(self.color);
        output.join(
            self.output.iter().rev().map(|(text, code)| (text, *code)),
            " ",
        );
        let why = Cell::of(why, code, self.color);
        self.rows.push(vec![read, siding, output, why]);
    }

    fn through(&mut self) -> Option<String> {
        let Some(Step::Through(token)) = self.steps.next_if(|s| matches!(s, Step::Through(_)))
        else {
            return None;
        };
        self.output.push((label(token), ink(token)));
        let kind = if matches!(token, Token::Number(_)) {
            "number"
        } else {
            "name"
        };
        Some(format!("{kind}: straight through"))
    }

    fn hold(&mut self) -> Option<String> {
        let Some(Step::Hold(token)) = self.steps.next_if(|s| matches!(s, Step::Hold(_))) else {
            return None;
        };
        self.siding.push(token);
        let why = if matches!(token, Token::LeftParen) {
            "opens a group"
        } else {
            "function: waits"
        };
        Some(String::from(why))
    }

    fn release_if(&mut self, wanted: impl Fn(&Token) -> bool) -> Option<&'t Token> {
        let step = self
            .steps
            .next_if(|step| matches!(step, Step::Release { token, .. } if wanted(token)))?;
        let Step::Release { token, .. } = step else {
            return None;
        };
        self.siding.pop();
        self.output.push((label(token), ink(token)));
        Some(token)
    }

    fn release_all(&mut self) -> Vec<&'t Token> {
        std::iter::from_fn(|| self.release_if(|_| true)).collect()
    }

    fn operator(&mut self, op: Operator) -> Option<String> {
        let left = self.release_all();
        let top = self.siding.last().copied();
        self.hold()?;

        let name = operator(op);
        if !left.is_empty() {
            let reason = why_leave(&left, op);
            return Some(format!("{reason}: {}, {name} waits", leave(&left)));
        }
        let rank = op.precedence();
        Some(match top {
            None => format!("siding empty: {name} waits"),
            Some(Token::Op(top)) if top.precedence() == rank => {
                format!("equal precedence ({rank}), right to left: the later {name} waits on top")
            }
            Some(Token::Op(top)) => format!(
                "{name} ({rank}) is tighter than {} ({}): waits on top",
                operator(*top),
                top.precedence()
            ),
            Some(func @ Token::Func(_)) => {
                format!("{} needs its value first: {name} waits on top", label(func))
            }
            Some(_) => String::from("first in the group: waits"),
        })
    }

    /// Closes a group, or returns what left before the parser found no `(`.
    fn close(&mut self) -> Result<String, Vec<&'t Token>> {
        let left = self.release_all();
        if self
            .steps
            .next_if(|step| matches!(step, Step::CloseGroup))
            .is_none()
        {
            return Err(left);
        }
        self.siding.pop();
        // Only a function leaves because its group closed. Any other release belongs to the next `)`.
        let func = self.release_if(|token| matches!(token, Token::Func(_)));
        Ok(match (left.is_empty(), func) {
            (true, None) => String::from("closes the group"),
            (true, Some(func)) => format!("closes the group: {} leaves", label(func)),
            (false, None) => format!("closes the group: {}", leave(&left)),
            (false, Some(func)) => {
                format!("closes the group: {}, then {}", leave(&left), label(func))
            }
        })
    }

    fn end(&mut self) {
        let left = self.release_all();
        let (why, code) = match (self.siding.is_empty(), left.is_empty()) {
            (true, true) => ("line ends: nothing is waiting", PLAIN),
            (true, false) => ("line ends: siding empties from the top", PLAIN),
            // Everything but an unclosed `(` leaves at the end.
            (false, _) => ("✗ line ends, but a ( is still open", FAILURE),
        };
        self.push_row(Cell::of("end", PLAIN, self.color), why, code);
    }
}

/// Why `left`, which is not empty, had to go before `op` could wait.
fn why_leave(left: &[&Token], op: Operator) -> String {
    let rank = op.precedence();
    let name = operator(op);
    let ops: Vec<Operator> = left
        .iter()
        .filter_map(|token| match token {
            Token::Op(op) => Some(*op),
            _ => None,
        })
        .collect();

    let mut reasons = Vec::new();
    if ops.len() < left.len() {
        reasons.push(String::from("functions go first"));
    }
    match ops.as_slice() {
        [] => {}
        [only] => reasons.push(match only.precedence().cmp(&rank) {
            Ordering::Equal => format!("equal precedence ({rank}), left to right"),
            _ => format!(
                "{} ({}) is tighter than {name} ({rank})",
                operator(*only),
                only.precedence()
            ),
        }),
        many if many.iter().all(|op| op.precedence() > rank) => {
            reasons.push(format!("operators tighter than {name} ({rank}) go first"));
        }
        _ => reasons.push(format!(
            "operators at least as tight as {name} ({rank}) go first"
        )),
    }
    reasons.join(", ")
}

/// "`+` leaves", "`*` then `+` leave" or "9 tokens leave".
fn leave(tokens: &[&Token]) -> String {
    match tokens {
        [only] => format!("{} leaves", label(only)),
        [_, _] | [_, _, _] => {
            let names: Vec<_> = tokens.iter().map(|token| label(token)).collect();
            format!("{} leave", names.join(" then "))
        }
        _ => format!("{} tokens leave", tokens.len()),
    }
}

/// A row for each token the VM ran, including one it could not run.
fn stack_rows(
    steps: Peekable<Iter<Step>>,
    rpn: &[(Cow<str>, &'static str)],
    result: &Result<f64, ShuntError>,
    color: bool,
) -> Vec<Vec<Cell>> {
    let mut stack: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    for step in steps {
        let (token, value) = match step {
            Step::Push { token, value } => (token, Ok(*value)),
            Step::Apply {
                token,
                operands,
                value,
            } => {
                stack.truncate(stack.len().saturating_sub(operands.len()));
                (token, value.ok_or_else(|| failed(token, operands)))
            }
            _ => continue,
        };
        let mut cell = Cell::new(color);
        match value {
            Ok(value) => {
                stack.push(number(value));
                cell.join(stack.iter().rev().map(|text| (text, NUMBER)), "  ");
            }
            Err(what) => cell.add(&what, FAILURE),
        }
        rows.push(vec![Cell::of(&label(token), ink(token), color), cell]);
    }

    // The VM records no step for a token that stops it before it has its operands.
    let what = match result {
        Err(ShuntError::UndefinedValue(_)) => "✗ has no value",
        Err(ShuntError::StackUnderflow(_)) => "✗ too few values on the stack",
        _ => return rows,
    };
    if let Some((text, code)) = rpn.get(rows.len()) {
        rows.push(vec![
            Cell::of(text, code, color),
            Cell::of(what, FAILURE, color),
        ]);
    }
    rows
}

/// What went wrong, e.g. `✗ 10 / 0`.
fn failed(token: &Token, operands: &[f64]) -> String {
    let name = label(token);
    match operands {
        // `-8 ^ 0.5` would read as `-(8 ^ 0.5)` to many people.
        [lhs, rhs] if lhs.is_sign_negative() => {
            format!("✗ ({}) {name} {}", number(*lhs), number(*rhs))
        }
        [lhs, rhs] => format!("✗ {} {name} {}", number(*lhs), number(*rhs)),
        _ => {
            let operands: Vec<String> = operands.iter().copied().map(number).collect();
            format!("✗ {name}({})", operands.join(", "))
        }
    }
}

/// A value in at most four decimals. Trailing zeros stay on a rounded one: `0.3000` is not `0.3`.
pub fn number(value: f64) -> String {
    if value.abs() < 1e15 {
        let exact = value.to_string();
        let rounded = format!("{value:.4}");
        if exact.len() <= rounded.len() {
            return exact;
        }
        if value.abs() >= 1e-3 {
            return rounded;
        }
    }
    let exact = format!("{value:e}");
    let rounded = format!("{value:.4e}");
    if exact.len() <= rounded.len() {
        exact
    } else {
        rounded
    }
}

/// How a token is shown. A number keeps all its digits, because it was typed that way.
fn label(token: &Token) -> Cow<'_, str> {
    match token {
        Token::Number(value) if *value == 0.0 || (1e-4..1e15).contains(value) => {
            Cow::Owned(value.to_string())
        }
        Token::Number(value) => Cow::Owned(format!("{value:e}")),
        Token::Identifier(name) => shorten(name),
        Token::Op(op) => Cow::Borrowed(operator(*op)),
        Token::Func(func) => Cow::Borrowed(match func {
            Function::Sin => "sin",
            Function::Cos => "cos",
            Function::Abs => "abs",
            Function::Sqrt => "sqrt",
            Function::Log => "log",
            Function::Fact => "fact",
        }),
        Token::Assign => Cow::Borrowed("="),
        Token::LeftParen => Cow::Borrowed("("),
        Token::RightParen => Cow::Borrowed(")"),
    }
}

const fn operator(op: Operator) -> &'static str {
    match op {
        Operator::Add => "+",
        Operator::Subtract => "-",
        Operator::Multiply => "*",
        Operator::Divide => "/",
        Operator::Modulo => "%",
        Operator::Power => "^",
        Operator::UnaryMinus => "neg",
        Operator::BitwiseAnd => "&",
        Operator::BitwiseOr => "|",
        Operator::BitwiseXor => "xor",
        Operator::ShiftLeft => "<<",
        Operator::ShiftRight => ">>",
    }
}

const fn ink(token: &Token) -> &'static str {
    match token {
        Token::Number(_) => NUMBER,
        Token::Identifier(_) => NAME,
        Token::Op(_) | Token::Func(_) => OPERATOR,
        Token::Assign | Token::LeftParen | Token::RightParen => PLAIN,
    }
}

fn shorten(name: &str) -> Cow<'_, str> {
    if name.chars().count() <= MAX_LABEL {
        return Cow::Borrowed(name);
    }
    let start: String = name.chars().take(MAX_LABEL - 1).collect();
    Cow::Owned(start + "…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use shuntvm::Engine;

    fn show(source: &str, color: bool) -> String {
        let mut out = Vec::new();
        assert!(write(&mut out, &Engine::new().trace(source), color).is_ok());
        String::from_utf8_lossy(&out).into_owned()
    }

    fn strip(text: &str) -> String {
        let mut plain = String::new();
        let mut parts = text.split("\x1b[");
        plain.extend(parts.next());
        plain.extend(
            parts
                .filter_map(|part| part.split_once('m'))
                .map(|(_, rest)| rest),
        );
        plain
    }

    /// Asserts that some line of the output is `line`, whatever the column widths.
    fn has(source: &str, line: &str) {
        let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
        let shown = show(source, false);
        assert!(
            shown.lines().any(|shown| words(shown) == line),
            "no `{line}` in:\n{shown}"
        );
    }

    #[test]
    fn shows_why_minus_five_squared_is_positive() {
        let expected = "\
SHUNTING YARD
 read   siding     output       why
 neg    neg                     siding empty: neg waits
 5      neg        5            number: straight through
 ^      ^          5 neg        neg (8) is tighter than ^ (7): neg leaves, ^ waits
 2      ^          5 neg 2      number: straight through
 end               5 neg 2 ^    line ends: siding empties from the top

STACK MACHINE
 run    stack
 5      5
 neg    -5
 2      -5  2
 ^      25
";
        assert_eq!(show("-5 ^ 2", false), expected);
    }

    #[test]
    fn shows_an_assignment_with_a_function_and_a_group() {
        let expected = "\
set aside for now: r =

SHUNTING YARD
 read   siding          output                    why
 5                      5                         number: straight through
 +      +               5                         siding empty: + waits
 neg    + neg           5                         neg (8) is tighter than + (5): waits on top
 2      + neg           5 2                       number: straight through
 *      + *             5 2 neg                   neg (8) is tighter than * (6): neg leaves, * waits
 sin    + * sin         5 2 neg                   function: waits
 (      + * sin (       5 2 neg                   opens a group
 pi     + * sin (       5 2 neg pi                name: straight through
 /      + * sin ( /     5 2 neg pi                first in the group: waits
 2      + * sin ( /     5 2 neg pi 2              number: straight through
 )      + *             5 2 neg pi 2 / sin        closes the group: / leaves, then sin
 end                    5 2 neg pi 2 / sin * +    line ends: siding empties from the top

STACK MACHINE
 run    stack
 5      5
 2      5  2
 neg    5  -2
 pi     5  -2  3.1416
 2      5  -2  3.1416  2
 /      5  -2  1.5708
 sin    5  -2  1
 *      5  -2
 +      3
";
        assert_eq!(show("r = 5 + -2 * sin(pi / 2)", false), expected);
    }

    #[test]
    fn shows_what_failed() {
        let expected = "\
SHUNTING YARD
 read   siding     output        why
 10                10            number: straight through
 /      /          10            siding empty: / waits
 (      / (        10            opens a group
 4      / (        10 4          number: straight through
 -      / ( -      10 4          first in the group: waits
 4      / ( -      10 4 4        number: straight through
 )      /          10 4 4 -      closes the group: - leaves
 end               10 4 4 - /    line ends: siding empties from the top

STACK MACHINE
 run    stack
 10     10
 4      10  4
 4      10  4  4
 -      10  0
 /      ✗ 10 / 0
";
        assert_eq!(show("10 / (4 - 4)", false), expected);
    }

    #[test]
    fn explains_every_way_an_operator_can_wait() {
        has(
            "1 - 2 + 3",
            "+ + 1 2 - equal precedence (5), left to right: - leaves, + waits",
        );
        has(
            "2 ^ 3 ^ 2",
            "^ ^ ^ 2 3 equal precedence (7), right to left: the later ^ waits on top",
        );
        has(
            "sin 1 + 2",
            "+ + 1 sin functions go first: sin leaves, + waits",
        );
        has("2 * sin 1 + 3", "+ + 2 1 sin * functions go first, * (6) is tighter than + (5): sin then * leave, + waits");
        has(
            "1 + 2 * 3 - 4",
            "- - 1 2 3 * + operators at least as tight as - (5) go first: * then + leave, - waits",
        );
        has(
            "2 * -3 + 4",
            "+ + 2 3 neg * operators tighter than + (5) go first: neg then * leave, + waits",
        );
        has(
            "----5 * 2",
            "* * 5 neg neg neg neg operators tighter than * (6) go first: 4 tokens leave, * waits",
        );
    }

    #[test]
    fn gives_each_closing_bracket_its_own_releases() {
        has("(1 + (2))", ") ( + 1 2 closes the group");
        has("(1 + (2))", ") 1 2 + closes the group: + leaves");
        has("sin((1))", ") 1 sin closes the group: sin leaves");
        has("(1)", "end 1 line ends: nothing is waiting");
    }

    #[test]
    fn writes_nothing_if_the_parser_never_ran() {
        for source in ["", "1 + @", ") @", "1.2.3", "pi = 3", "a ="] {
            assert_eq!(show(source, false), "", "{source}");
        }
        assert_eq!(show("a = pi = 3", false), "set aside for now: a =\n");
    }

    #[test]
    fn stops_where_the_parser_stopped() {
        for (source, line) in [
            (")", ") ✗ there is no ( to close"),
            (
                "1 + 2) * 3",
                ") 1 2 + ✗ + leaves, but there is no ( to close",
            ),
            (
                "2 * (1 + 3",
                "end * ( 2 1 3 + ✗ line ends, but a ( is still open",
            ),
            ("1 + = 2", "= + 1 ✗ = only works after a name at the start"),
        ] {
            has(source, line);
            let shown = show(source, false);
            assert!(shown.lines().last().is_some_and(|last| last.contains('✗')));
            assert!(!shown.contains("STACK"), "{shown}");
        }
    }

    #[test]
    fn stops_where_the_vm_stopped() {
        for (source, last) in [
            ("1 + x", " x      ✗ has no value"),
            ("1 +", " +      ✗ too few values on the stack"),
            ("1 2", " 2      1  2"),
            ("sqrt(-4)", " sqrt    ✗ sqrt(-4)"),
            ("(-8) ^ 0.5", " ^      ✗ (-8) ^ 0.5"),
            ("1 << 64", " <<     ✗ 1 << 64"),
        ] {
            assert_eq!(show(source, false).lines().last(), Some(last), "{source}");
        }
        assert!(!show("()", false).contains("STACK"));
    }

    #[test]
    fn rounds_values_without_hiding_it() {
        for (value, text) in [
            (0.0, "0"),
            (0.3, "0.3"),
            (0.1 + 0.2, "0.3000"),
            (2.000_001, "2.0000"),
            (-1.0 / 3.0, "-0.3333"),
            (0.0001, "0.0001"),
            (0.000_123_456, "1.2346e-4"),
            (1e-300, "1e-300"),
            (123_456_789.0, "123456789"),
            (1.5e20, "1.5e20"),
            (f64::MAX, "1.7977e308"),
        ] {
            assert_eq!(number(value), text);
        }
        has("1.23456789", "1.23456789 1.2346");
    }

    #[test]
    fn color_only_adds_codes_and_no_line_ends_in_a_space() {
        for source in [
            "r = 5 + -2 * sin(pi / 2)",
            "10 / (4 - 4)",
            "(1",
            "1 + 2)",
            "x",
        ] {
            let plain = show(source, false);
            let colored = show(source, true);
            assert!(!plain.contains('\x1b'));
            assert!(colored.contains('\x1b'));
            assert_eq!(strip(&colored), plain);
            assert!(plain.lines().all(|line| !line.ends_with(' ')), "{plain}");
        }
    }

    #[test]
    fn keeps_long_expressions_narrow() {
        let name = "x".repeat(50_000);
        for source in [
            "1 + ".repeat(50_000) + "1",
            "(".repeat(50_000) + "1",
            "2 ^ ".repeat(50_000) + "1",
            "-".repeat(50_000) + "1 + 1",
            "a = ".repeat(50_000) + "1",
            format!("{name} = {name}"),
        ] {
            let shown = show(&source, false);
            let widest = shown.lines().map(|line| line.chars().count()).max();
            assert!(widest.is_some_and(|width| width < 200), "{widest:?}");
        }
        has(
            "1 2 3 4 5 6 7 8 9 10 11 12 13 14 15",
            "15 … 4 5 6 7 8 9 10 11 12 13 14 15 number: straight through",
        );
    }
}
